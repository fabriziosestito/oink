// A page for `ui.pages`: the reader chooses the one item that counts in checks.

fn init(hero) { #{ held: "" } }

// The story can take the held item away.
fn update(state, hero) {
    if !(state.held in hero.items.map(|item| item.id)) { state.held = ""; }
    state
}

fn view(state, hero) {
    let lines = [];
    for item in hero.items {
        let line = entry(item.name, "hold:" + item.id);
        line.detail = item.description;
        line.selected = item.id == state.held;
        lines.push(line);
    }
    let hint = text("Select the item that you hold. Only this one counts.");
    hint.dim = true;
    column([hint, list(lines)])
}

fn input(state, hero, action) {
    state.held = action.split(":")[1];
    state
}

fn item_active(state, hero, id) { id == state.held }
