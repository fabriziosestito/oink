// A page with spells to keep ready. A ready spell helps one ability. The reader
// holds one of them, or two with the spellbook, and each change costs health.

fn spells() {
    [
        #{ id: "ember", ability: "sorcery", name: "Ember", detail: "sorcery +1" },
        #{ id: "veil", ability: "ward", name: "Veil", detail: "ward +1" },
        #{ id: "owl", ability: "sight", name: "Owl Eyes", detail: "sight +1" },
    ]
}

fn init(hero) {
    #{ ready: [] }
}

fn room(hero) {
    if hero.items.some(|it| it.id == "spellbook") { 2 } else { 1 }
}

fn view(state, hero) {
    let room = room(hero);
    let free = room - state.ready.len();
    let able = !hero.busy && hero.resources.health.value > 1;
    let lines = [];
    for it in spells() {
        let ready = it.id in state.ready;
        let line = #{ label: it.name };
        if able && !ready { line.action = "ready:" + it.id; }
        line.detail = it.detail + if ready { ", ready" } else { "" };
        line.selected = ready;
        lines.push(line);
    }
    let hint = text(if hero.busy {
        "You cannot change a spell now."
    } else if !able {
        "You are too weak to change a spell."
    } else if free > 0 {
        "Select a spell to make it ready. It costs 1 health."
    } else {
        "A new spell takes the place of the oldest. It costs 1 health."
    });
    hint.dim = true;
    column([
        text(if room == 1 { "You can keep one spell ready." } else { "With the spellbook, you can keep two spells ready." }),
        list(lines),
        hint,
    ])
}

fn input(state, hero, action) {
    damage_resource("health", 1);
    if state.ready.len() >= room(hero) { state.ready.remove(0); }
    state.ready.push(action.split(":")[1]);
    state
}

fn check_modifiers(state, hero, check) {
    let bonuses = [];
    for it in spells() {
        if it.id in state.ready && it.ability == check.ability {
            bonuses.push(#{ source: it.name, value: 1 });
        }
    }
    bonuses
}
