// The creation of the character: three points for three abilities, or a preset.
// The rules hold the sheet and the points, so the state keeps only the outcome.

fn most() { 3 }

fn pictures() { #{ sorcery: "art/ring.png", ward: "art/hood.png", sight: "art/spellbook.png" } }

fn start(state, hero, argument) {
    reset_character();
    #{}
}

fn view(state, hero) {
    let left = hero.points.ability;
    let parts = [
        heading(if left == 1 { "1 point left" } else { left + " points left" }),
        abilities(hero),
    ];
    if left == 0 { parts.push(button("Go to the tower", "done")); }
    parts.push(heading("Or choose a past"));
    for it in definitions("preset") { parts.push(button(it.name, "preset:" + it.id)); }
    column(parts)
}

// One line for each ability: its picture, its name, and its points between - and +.
fn abilities(hero) {
    let pieces = [];
    let all = definitions("ability");
    for (it, line) in all {
        let level = level(hero, it.id);
        let y = line * 2;
        let picture = piece(0, y, 2, 2, it.name);
        picture.image = pictures()[it.id];
        pieces.push(picture);
        pieces.push(piece(2, y, 5, 2, it.name + ": " + it.description));
        pieces.push(key(7, y, "-", "less:" + it.id, level > 0));
        for point in 0..most() {
            let mark = piece(9 + point, y, 1, 2, if point < level { "●" } else { "" });
            mark.dim = point >= level;
            pieces.push(mark);
        }
        pieces.push(key(12, y, "+", "more:" + it.id, hero.points.ability > 0));
    }
    board(14, all.len() * 2, pieces)
}

fn key(x, y, label, action, works) {
    let key = piece(x, y, 2, 2, label);
    if works { key.action = action; } else { key.dim = true; }
    key
}

fn level(hero, id) {
    if id in hero.abilities { hero.abilities[id] } else { 0 }
}

fn input(state, hero, action) {
    let words = action.split(":");
    switch words[0] {
        "more" => spend_point("ability", words[1]),
        "less" => take_back(hero, words[1]),
        "preset" => apply_preset(words[1]),
        "done" => state.outcome = "done",
    }
    state
}

// A spent point does not come back, so start again and spend the others.
fn take_back(hero, id) {
    reset_character();
    for it in definitions("ability") {
        let points = level(hero, it.id) - if it.id == id { 1 } else { 0 };
        for point in 0..points { spend_point("ability", it.id); }
    }
}
