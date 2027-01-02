// A backpack with slots. An item lies at a place in the bag, or the hero wears
// it in a slot. Worn gear counts in checks, and packed gear does not.
//
// State:
//   places: item id -> #{ x, y } in the bag, or #{ slot } when worn
//   held:   the id of the selected item, or ""

// A function cannot read a constant of the script, so these two hold them.
fn bag() { #{ columns: 8, rows: 5 } }

fn slots() {
    [
        #{ id: "head", name: "Head", x: 2, y: 0, width: 2, height: 2, image: "art/slot-head.png" },
        #{ id: "body", name: "Body", x: 2, y: 2, width: 2, height: 3, image: "art/slot-body.png" },
        #{ id: "hand", name: "Hand", x: 0, y: 1, width: 2, height: 3, image: "art/slot-hand.png" },
        #{ id: "off_hand", name: "Off hand", x: 4, y: 1, width: 2, height: 3, image: "art/slot-off-hand.png" },
        #{ id: "finger", name: "Ring", x: 4, y: 0, width: 1, height: 1, image: "art/slot-finger.png" },
    ]
}

fn init(hero) {
    update(#{ places: #{}, held: "" }, hero)
}

// Forget the items that are gone, and pack the new ones.
fn update(state, hero) {
    let places = #{};
    for item in hero.items {
        if item.id in state.places {
            places[item.id] = state.places[item.id];
        }
    }
    state.places = places;
    for item in hero.items {
        if !(item.id in state.places) {
            state = pack(state, hero, item);
        }
    }
    if !(state.held in hero.items.map(|item| item.id)) {
        state.held = "";
    }
    state
}

fn view(state, hero) {
    let held = find(hero, state.held);
    let parts = [
        row([
            column([heading("Worn"), worn(state, hero, held)]),
            column([heading("Backpack"), packed(state, hero, held)]),
        ]),
    ];
    if held == () {
        let hint = text("Select an item to wear it or to move it.");
        hint.dim = true;
        parts.push(hint);
    } else {
        parts += details(state, hero, held);
    }
    let loose = [];
    for item in hero.items {
        if !(item.id in state.places) {
            let line = entry(item.name, "take:" + item.id);
            line.selected = item.id == state.held;
            loose.push(line);
        }
    }
    if loose.len() > 0 {
        parts.push(heading("No room in the backpack"));
        parts.push(list(loose));
    }
    column(parts)
}

fn input(state, hero, action) {
    let words = action.split(":");
    let held = find(hero, state.held);
    switch words[0] {
        "take" => state.held = if state.held == words[1] { "" } else { words[1] },
        "put" => {
            state.places[held.id] = #{ x: parse_int(words[1]), y: parse_int(words[2]) };
            state.held = "";
        }
        "wear" => {
            let before = worn_in(state, hero, held.data.slot);
            state.places.remove(held.id);
            if before != () {
                state.places.remove(before.id);
            }
            state.places[held.id] = #{ slot: held.data.slot };
            if before != () {
                state = pack(state, hero, before);
            }
            state.held = "";
        }
        "drink" => use_item(words[1]),
        "pack" => {
            state.places.remove(held.id);
            state = pack(state, hero, held);
            state.held = "";
        }
    }
    state
}

fn item_active(state, hero, id) {
    is_worn(state, id)
}

fn check_modifiers(state, hero, check) {
    if check.ability == "ward" && is_worn(state, "hood") && is_worn(state, "robe") {
        [#{ source: "hood and robe", value: 1 }]
    } else {
        []
    }
}

fn worn(state, hero, held) {
    let pieces = [];
    for slot in slots() {
        let item = worn_in(state, hero, slot.id);
        let fits = held != () && held.data.slot == slot.id && !is_worn(state, held.id);
        if item == () {
            let empty = piece(slot.x, slot.y, slot.width, slot.height, slot.name);
            empty.dim = !fits;
            empty.image = slot.image;
            if fits { empty.action = "wear:" + slot.id; }
            pieces.push(empty);
        } else {
            let full = item_piece(state, item, slot.x, slot.y, slot.width, slot.height);
            if fits { full.action = "wear:" + slot.id; }
            pieces.push(full);
        }
    }
    board(6, 5, pieces)
}

fn packed(state, hero, held) {
    let bag = bag();
    let pieces = [];
    let taken = if held == () { [] } else { taken(state, hero, held.id) };
    for y in 0..bag.rows {
        for x in 0..bag.columns {
            let cell = piece(x, y, 1, 1, "");
            cell.dim = true;
            if held != () && fits(taken, held, x, y) {
                cell.label = "+";
                cell.action = "put:" + x + ":" + y;
            }
            pieces.push(cell);
        }
    }
    for item in hero.items {
        let place = state.places[item.id];
        if place != () && "x" in place {
            pieces.push(item_piece(state, item, place.x, place.y, item.data.width, item.data.height));
        }
    }
    board(bag.columns, bag.rows, pieces)
}

fn item_piece(state, item, x, y, width, height) {
    let piece = piece(x, y, width, height, full_name(item));
    if item.image != "" { piece.image = item.image; }
    piece.action = "take:" + item.id;
    piece.selected = item.id == state.held;
    piece
}

fn full_name(item) {
    if item.count > 1 { item.name + " x" + item.count } else { item.name }
}

fn details(state, hero, item) {
    let parts = [heading(full_name(item)), text(item.description)];
    for id in item.modifiers.abilities.keys() {
        let value = item.modifiers.abilities[id];
        let sign = if value > 0 { "+" } else { "" };
        parts.push(text(sign + value + " " + id));
    }
    for id in item.resources.keys() {
        let value = item.resources[id];
        let sign = if value > 0 { "+" } else { "" };
        parts.push(text(sign + value + " " + id));
    }
    if item.damage > 0 { parts.push(text("Damage " + item.damage)); }
    if item.consumable {
        if hero.busy {
            parts.push(text("You have no time for it now."));
        } else {
            parts.push(button("Drink it", "drink:" + item.id));
        }
        return parts;
    }
    if is_worn(state, item.id) {
        parts.push(button("Put it in the backpack", "pack:"));
    } else {
        parts.push(button("Wear it", "wear:" + item.data.slot));
    }
    parts
}

fn find(hero, id) {
    for item in hero.items {
        if item.id == id { return item; }
    }
    ()
}

fn is_worn(state, id) {
    id in state.places && "slot" in state.places[id]
}

fn worn_in(state, hero, slot) {
    for item in hero.items {
        if is_worn(state, item.id) && state.places[item.id].slot == slot { return item; }
    }
    ()
}

// Put the item in the first free place. Without one, it has no place.
fn pack(state, hero, item) {
    let bag = bag();
    let taken = taken(state, hero, item.id);
    for y in 0..bag.rows {
        for x in 0..bag.columns {
            if fits(taken, item, x, y) {
                state.places[item.id] = #{ x: x, y: y };
                return state;
            }
        }
    }
    state
}

// One value for each cell of the bag, row by row: true under another item.
fn taken(state, hero, id) {
    let bag = bag();
    let cells = [];
    cells.pad(bag.columns * bag.rows, false);
    for item in hero.items {
        let place = state.places[item.id];
        if item.id == id || place == () || !("x" in place) { continue; }
        for y in place.y..place.y + item.data.height {
            for x in place.x..place.x + item.data.width {
                cells[y * bag.columns + x] = true;
            }
        }
    }
    cells
}

fn fits(taken, item, x, y) {
    let bag = bag();
    if x + item.data.width > bag.columns || y + item.data.height > bag.rows { return false; }
    for down in y..y + item.data.height {
        for across in x..x + item.data.width {
            if taken[down * bag.columns + across] { return false; }
        }
    }
    true
}
