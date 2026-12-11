//! Téléchargement et vérification SHA-256 des modèles locaux (unifié macOS,
//! Windows, Linux) :
//! - Cohere Transcribe 2.0 / 2.0 Nano (MLX safetensors sur Apple Silicon ;
//!   ONNX + décompression `byte-shuffle-gzip-v1` sur Windows & Linux)
//! - Diarisation intervenants (Pyannote 3.0 + NVIDIA TitaNet)

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use flate2::read::GzDecoder;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::engine::{self, COMPLETE_MARKER};

#[derive(Clone, Debug, Default, Serialize)]
pub struct DownloadProgress {
    pub active: bool,
    pub model_id: String,
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub progress: f32,
    pub error: Option<String>,
}

static PROGRESS: Mutex<Option<DownloadProgress>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);

pub fn progress() -> DownloadProgress {
    PROGRESS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

pub fn cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

fn update_progress(p: DownloadProgress) {
    *PROGRESS.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
}

/// Démarre le téléchargement d'un modèle Cohere Transcribe 2 en arrière-plan.
pub fn start_model_download(model_id: String, on_done: Arc<dyn Fn() + Send + Sync>) -> Result<()> {
    let spec = engine::CATALOG
        .iter()
        .find(|m| m.file == model_id)
        .context("Modèle introuvable dans le catalogue")?;

    if progress().active {
        bail!("Un téléchargement est déjà en cours");
    }

    CANCEL.store(false, Ordering::SeqCst);
    let downloads = spec.downloads();
    let total: u64 = downloads.iter().map(|d| d.2).sum();
    let dest_root = engine::install_dir().join(spec.file);

    update_progress(DownloadProgress {
        active: true,
        model_id: model_id.clone(),
        stage: "Préparation…".into(),
        downloaded_bytes: 0,
        total_bytes: total,
        progress: 0.0,
        error: None,
    });

    std::thread::Builder::new()
        .name("diktation-download".into())
        .spawn(move || {
            let res = run_model_download(&model_id, &dest_root, &downloads, total);
            match res {
                Ok(()) => {
                    update_progress(DownloadProgress {
                        active: false,
                        model_id,
                        stage: "Installé".into(),
                        downloaded_bytes: total,
                        total_bytes: total,
                        progress: 1.0,
                        error: None,
                    });
                    on_done();
                }
                Err(e) => {
                    update_progress(DownloadProgress {
                        active: false,
                        model_id,
                        stage: "Erreur".into(),
                        downloaded_bytes: 0,
                        total_bytes: total,
                        progress: 0.0,
                        error: Some(e.to_string()),
                    });
                    on_done();
                }
            }
        })?;

    Ok(())
}

fn run_model_download(
    model_id: &str,
    dest_root: &Path,
    downloads: &[(String, String, u64, &'static str)],
    total_bytes: u64,
) -> Result<()> {
    fs::create_dir_all(dest_root)?;
    let agent = ureq::Agent::new_with_defaults();
    let mut completed: u64 = 0;

    for (rel_path, url, expected_bytes, expected_sha256) in downloads {
        if CANCEL.load(Ordering::SeqCst) {
            bail!("Téléchargement annulé");
        }
        let target = dest_root.join(rel_path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }

        // Déjà présent et valide ?
        if fs::metadata(&target).is_ok_and(|m| m.len() == *expected_bytes)
            && (expected_sha256.is_empty() || sha256_file(&target).ok().as_deref() == Some(*expected_sha256))
        {
            completed += *expected_bytes;
            continue;
        }

        let tmp = target.with_extension("part");
        let resp = agent
            .get(url)
            .call()
            .with_context(|| format!("téléchargement impossible : {rel_path}"))?;
        let mut reader = resp.into_body().into_reader();
        let mut out = File::create(&tmp)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        let mut file_done: u64 = 0;
        let mut last_report = std::time::Instant::now();

        loop {
            if CANCEL.load(Ordering::SeqCst) {
                let _ = fs::remove_file(&tmp);
                bail!("Téléchargement annulé");
            }
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            file_done += n as u64;
            if last_report.elapsed() >= std::time::Duration::from_millis(120) {
                let cur = completed + file_done;
                update_progress(DownloadProgress {
                    active: true,
                    model_id: model_id.to_string(),
                    stage: format!("Téléchargement de {rel_path}…"),
                    downloaded_bytes: cur,
                    total_bytes,
                    progress: if total_bytes > 0 {
                        (cur as f32 / total_bytes as f32).clamp(0.0, 0.99)
                    } else {
                        0.0
                    },
                    error: None,
                });
                last_report = std::time::Instant::now();
            }
        }
        out.flush()?;
        drop(out);

        if !expected_sha256.is_empty() {
            let actual = hex_lower(&hasher.finalize());
            if actual != *expected_sha256 {
                let _ = fs::remove_file(&tmp);
                bail!("Empreinte SHA-256 invalide pour {rel_path}");
            }
        }
        fs::rename(&tmp, &target)?;
        completed += *expected_bytes;
    }

    // Sur Windows/Linux (bundle ONNX `.bsgz`), décompression `byte-shuffle-gzip-v1`
    // des poids externes `*.onnx.data.bsgz` → `*.onnx.data`.
    if dest_root.join("config.json").exists() {
        unpack_bsgz_if_present(model_id, dest_root, total_bytes)?;
    }

    fs::write(dest_root.join(COMPLETE_MARKER), b"ok\n")?;
    Ok(())
}

/// Décompresse les fichiers `.bsgz` déclarés dans `config.json["onnx_bundle"]`
/// selon le format `byte-shuffle-gzip-v1` (blocs de 1 Mio, 4 voies d'octets).
pub fn unpack_bsgz_if_present(model_id: &str, root: &Path, total_bytes: u64) -> Result<()> {
    let raw = fs::read_to_string(root.join("config.json"))?;
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Ok(());
    };
    let Some(bundle) = json.get("onnx_bundle") else {
        return Ok(());
    };
    let block_bytes = bundle["storage_block_bytes"]
        .as_u64()
        .unwrap_or(1024 * 1024) as usize;
    let Some(files) = bundle["files"].as_object() else {
        return Ok(());
    };

    for (name, entry) in files {
        let encoding = entry["encoding"].as_str().unwrap_or("raw");
        if encoding != "byte-shuffle-gzip-v1" {
            continue;
        }
        let asset = entry["asset"].as_str().context("champ asset manquant")?;
        let target_bytes = entry["bytes"].as_u64().context("champ bytes manquant")?;
        let target_sha = entry["sha256"].as_str().unwrap_or("");
        let source_path = safe_join(root, asset)?;
        let target_path = safe_join(root, name)?;
        if !source_path.exists() {
            continue;
        }
        if fs::metadata(&target_path).is_ok_and(|m| m.len() == target_bytes) {
            continue;
        }
        update_progress(DownloadProgress {
            active: true,
            model_id: model_id.to_string(),
            stage: format!("Décompression de {name}…"),
            downloaded_bytes: total_bytes,
            total_bytes,
            progress: 0.96,
            error: None,
        });
        restore_byte_shuffle_gzip(&source_path, &target_path, target_bytes, target_sha, block_bytes)?;
        let _ = fs::remove_file(&source_path);
    }
    Ok(())
}

pub fn restore_byte_shuffle_gzip(
    source: &Path,
    target: &Path,
    expected_bytes: u64,
    expected_sha256: &str,
    block_bytes: usize,
) -> Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = target.with_extension("unpack");
    let mut decoder = GzDecoder::new(File::open(source)?);
    let mut out = File::create(&tmp)?;
    let mut hasher = Sha256::new();
    let mut remaining = expected_bytes as usize;
    let mut buf = vec![0u8; block_bytes];
    let mut restored = vec![0u8; block_bytes];

    while remaining > 0 {
        let count = remaining.min(block_bytes);
        decoder
            .read_exact(&mut buf[..count])
            .with_context(|| format!("fichier compressé tronqué : {}", source.display()))?;
        let aligned = (count / 4) * 4;
        let stride = aligned / 4;
        for i in 0..stride {
            restored[i * 4] = buf[i];
            restored[i * 4 + 1] = buf[stride + i];
            restored[i * 4 + 2] = buf[2 * stride + i];
            restored[i * 4 + 3] = buf[3 * stride + i];
        }
        if aligned < count {
            restored[aligned..count].copy_from_slice(&buf[aligned..count]);
        }
        out.write_all(&restored[..count])?;
        hasher.update(&restored[..count]);
        remaining -= count;
    }
    out.flush()?;
    drop(out);

    if !expected_sha256.is_empty() {
        let actual = hex_lower(&hasher.finalize());
        if actual != expected_sha256 {
            let _ = fs::remove_file(&tmp);
            bail!("Empreinte SHA-256 invalide après décompression : {}", target.display());
        }
    }
    fs::rename(&tmp, target)?;
    Ok(())
}

fn safe_join(root: &Path, rel: &str) -> Result<PathBuf> {
    let p = Path::new(rel);
    if p.is_absolute() || rel.contains("..") {
        bail!("chemin de modèle non autorisé : {rel}");
    }
    Ok(root.join(p))
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;

    #[test]
    fn restores_byte_shuffle_gzip_roundtrip() {
        let original: Vec<u8> = (0..1024u32).flat_map(|i| (i as f32 * 0.25).to_le_bytes()).collect();
        let stride = original.len() / 4;
        let mut shuffled = vec![0u8; original.len()];
        for i in 0..stride {
            shuffled[i] = original[i * 4];
            shuffled[stride + i] = original[i * 4 + 1];
            shuffled[2 * stride + i] = original[i * 4 + 2];
            shuffled[3 * stride + i] = original[i * 4 + 3];
        }
        let dir = std::env::temp_dir().join(format!("diktation-bsgz-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("test.bsgz");
        let dst = dir.join("test.bin");
        {
            let mut enc = GzEncoder::new(File::create(&src).unwrap(), Compression::fast());
            enc.write_all(&shuffled).unwrap();
            enc.finish().unwrap();
        }
        let expected_sha = hex_lower(&Sha256::digest(&original));
        restore_byte_shuffle_gzip(&src, &dst, original.len() as u64, &expected_sha, 1024 * 1024).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), original);
        let _ = fs::remove_dir_all(&dir);
    }
}
