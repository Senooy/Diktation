// Recettes & Modèles IA : gabarits de synthèse pour « Améliorer ».

import SwiftUI

struct RecipesView: View {
    @EnvironmentObject var core: CoreModel
    @State private var editing: RecipeEntry?
    @State private var creating = false

    var body: some View {
        let recipes = core.state.meetings.recipes
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                HStack(alignment: .firstTextBaseline) {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(tr("Recettes & Modèles", "Recipes & Templates")).display(32)
                        Text(tr("Choisissez comment l'IA structure et enrichit vos notes après chaque échange.",
                                "Control how AI structures and enhances your notes after every conversation."))
                            .body(13).foregroundStyle(Ink.secondary)
                    }
                    Spacer()
                    Button {
                        creating = true
                    } label: {
                        Label(tr("Nouvelle recette", "New recipe"), systemImage: "plus")
                    }
                    .buttonStyle(BlackButtonStyle())
                }

                VStack(spacing: 10) {
                    ForEach(recipes) { recipe in
                        Card(padding: 16) {
                            HStack(alignment: .top, spacing: 14) {
                                Image(systemName: recipe.icon == "sparkles" ? "doc.text" : recipe.icon)
                                    .font(.system(size: 14, weight: .light))
                                    .foregroundStyle(Ink.secondary)
                                    .frame(width: 34, height: 34)
                                    .background(RoundedRectangle(cornerRadius: 9).fill(Ink.elevated))

                                VStack(alignment: .leading, spacing: 5) {
                                    HStack(spacing: 8) {
                                        Text(recipe.name).body(14, weight: .semibold).foregroundStyle(Ink.primary)
                                        if recipe.is_builtin {
                                            Text(tr("Intégré", "Built-in"))
                                                .font(.system(size: 10, weight: .medium))
                                                .foregroundStyle(Ink.muted)
                                                .padding(.horizontal, 6).padding(.vertical, 2)
                                                .background(Capsule().fill(Ink.elevated))
                                        }
                                    }
                                    Text(recipe.prompt)
                                        .body(12.5).foregroundStyle(Ink.secondary)
                                        .fixedSize(horizontal: false, vertical: true)
                                        .lineSpacing(2)
                                }
                                Spacer(minLength: 10)
                                HStack(spacing: 6) {
                                    Button(tr("Modifier", "Edit")) { editing = recipe }
                                        .buttonStyle(QuietButtonStyle())
                                    if !recipe.is_builtin {
                                        Button {
                                            core.send("meeting_recipe_delete", ["recipe_id": recipe.id])
                                        } label: { Image(systemName: "trash") }
                                        .buttonStyle(QuietButtonStyle(destructive: true))
                                    }
                                }
                            }
                        }
                    }
                }
            }
            .frame(maxWidth: 740, alignment: .leading)
            .padding(.horizontal, 36)
            .padding(.top, 36)
            .padding(.bottom, 48)
            .frame(maxWidth: .infinity, alignment: .center)
        }
        .background(Ink.paper)
        .sheet(isPresented: $creating) {
            RecipeEditorSheet(recipe: nil) { name, icon, prompt in
                core.send("meeting_recipe_save", ["name": name, "icon": icon, "prompt": prompt])
            }
        }
        .sheet(item: $editing) { recipe in
            RecipeEditorSheet(recipe: recipe) { name, icon, prompt in
                core.send("meeting_recipe_save", ["recipe_id": recipe.id, "name": name, "icon": icon, "prompt": prompt])
            }
        }
    }
}

private struct RecipeEditorSheet: View {
    @Environment(\.dismiss) private var dismiss
    let recipe: RecipeEntry?
    let onSave: (String, String, String) -> Void

    @State private var name: String
    @State private var icon: String
    @State private var prompt: String

    private let icons = ["sparkles", "briefcase", "person.2", "checklist", "checkmark.circle", "envelope", "lightbulb", "doc.text", "bolt", "star"]

    init(recipe: RecipeEntry?, onSave: @escaping (String, String, String) -> Void) {
        self.recipe = recipe
        self.onSave = onSave
        _name = State(initialValue: recipe?.name ?? "")
        _icon = State(initialValue: recipe?.icon ?? "sparkles")
        _prompt = State(initialValue: recipe?.prompt ?? "")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(recipe == nil ? tr("Nouvelle recette", "New recipe") : tr("Modifier la recette", "Edit recipe"))
                .display(22)

            VStack(alignment: .leading, spacing: 6) {
                Text(tr("Nom", "Name")).body(11.5, weight: .semibold).foregroundStyle(Ink.secondary)
                Field(placeholder: tr("Ex. Comité produit, Entretien candidat…", "e.g. Product Review, Candidate Interview…"), text: $name)
            }

            VStack(alignment: .leading, spacing: 6) {
                Text(tr("Icône", "Icon")).body(11.5, weight: .semibold).foregroundStyle(Ink.secondary)
                HStack(spacing: 6) {
                    ForEach(icons, id: \.self) { sym in
                        Button { icon = sym } label: {
                            Image(systemName: sym)
                                .font(.system(size: 13))
                                .foregroundStyle(icon == sym ? Ink.buttonInk : Ink.secondary)
                                .frame(width: 30, height: 30)
                                .background(RoundedRectangle(cornerRadius: 8).fill(icon == sym ? Ink.buttonFill : Ink.elevated))
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            VStack(alignment: .leading, spacing: 6) {
                Text(tr("Instructions pour l'IA", "Instructions for AI")).body(11.5, weight: .semibold).foregroundStyle(Ink.secondary)
                TextEditor(text: $prompt)
                    .font(BrandFont.text(13))
                    .foregroundStyle(Ink.primary)
                    .scrollContentBackground(.hidden)
                    .padding(10)
                    .frame(height: 150)
                    .background(RoundedRectangle(cornerRadius: 10).fill(Ink.elevated))
                    .overlay(RoundedRectangle(cornerRadius: 10).stroke(Ink.hairline, lineWidth: 0.9))
            }

            HStack {
                Spacer()
                Button(tr("Annuler", "Cancel")) { dismiss() }.buttonStyle(QuietButtonStyle())
                Button(tr("Enregistrer", "Save")) {
                    onSave(name, icon, prompt)
                    dismiss()
                }
                .buttonStyle(BlackButtonStyle())
                .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || prompt.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .padding(24)
        .frame(width: 500)
        .background(Ink.canvas)
    }
}
