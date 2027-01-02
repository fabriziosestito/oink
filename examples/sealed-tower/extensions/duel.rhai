// A duel of spells. The enemy shows its next move, and the reader answers it.
// Focus makes the next bolt stronger, and a good ward turns a bolt away.
//
// State:
//   enemy:   the id in the rulebook, which the story passes
//   life:    the life that the enemy has left
//   focus:   the focus of the reader, from 0 to 3
//   charged: the next bolt of the enemy does double damage
//   next:    the move that the enemy shows: "bolt", "charge", or "guard"
//   log:     what happened in the last round
//   outcome: "won", "lost", or "left", which ends the duel

fn most_focus() { 3 }

fn start(state, hero, argument) {
    let foe = enemy(argument);
    #{ enemy: argument, life: foe.hp, focus: 0, charged: false, next: next_move(false), log: [] }
}

fn next_move(charged) {
    let number = roll(6);
    if charged || number <= 3 { "bolt" } else if number <= 5 { "charge" } else { "guard" }
}

fn view(state, hero) {
    let foe = enemy(state.enemy);
    let health = hero.resources.health;
    let parts = [
        row([bar("You", health.value, health.max), bar(foe.name, state.life, foe.hp)]),
        bar("Focus", state.focus, most_focus()),
    ];
    for line in state.log { parts.push(text(line)); }
    parts.push(heading(sign(state)));
    parts.push(button("Throw a bolt, damage " + bolt_damage(state), "bolt"));
    parts.push(button("Raise a ward", "ward"));
    if state.focus < most_focus() { parts.push(button("Gather focus", "gather")); }
    for item in hero.items {
        if item.consumable {
            parts.push(button("Drink: " + item.name + " (" + item.count + ")", "drink:" + item.id));
        }
    }
    parts.push(button("Step away", "leave"));
    column(parts)
}

fn sign(state) {
    switch state.next {
        "bolt" => if state.charged { "Its rod burns white. A double bolt comes." } else { "It aims its rod at you." },
        "charge" => "It draws the light out of the room.",
        "guard" => "It hides behind a shield of glass.",
    }
}

fn bolt_damage(state) { 2 + 2 * state.focus }

fn input(state, hero, action) {
    if action == "leave" {
        state.outcome = "left";
        return state;
    }
    let foe = enemy(state.enemy);
    let warded = false;
    state.log = [];
    switch action.split(":")[0] {
        "bolt" => {
            let defense = if state.next == "guard" { foe.defense + 4 } else { foe.defense };
            let check = roll_check("sorcery", defense, "", 0);
            if check.success {
                state.life = max(0, state.life - bolt_damage(state));
                state.log.push("Your bolt hits for " + bolt_damage(state) + "." + rolled(check));
            } else {
                state.log.push("Your bolt goes wide." + rolled(check));
            }
            state.focus = 0;
        }
        "ward" => {
            let strength = foe.attack.level + if state.charged { 2 } else { 0 };
            let check = roll_check("ward", 7 + strength, "", 0);
            warded = check.success;
            state.log.push((if warded { "Your ward holds." } else { "Your ward breaks." }) + rolled(check));
        }
        "gather" => {
            state.focus += 1;
            state.log.push("You gather your focus.");
        }
        "drink" => {
            use_item(action.split(":")[1]);
            state.log.push("You drink, and the pain fades.");
        }
    }
    if state.life == 0 {
        state.outcome = "won";
        return state;
    }
    answer(state, foe, warded)
}

// The enemy makes the move that it showed.
fn answer(state, foe, warded) {
    if state.next == "bolt" {
        let damage = if state.charged { foe.damage * 2 } else { foe.damage };
        state.charged = false;
        if warded {
            state.focus = min(most_focus(), state.focus + 1);
            state.log.push("Its bolt breaks on the ward and leaves you its focus.");
        } else {
            state.log.push("Its bolt hits you for " + damage + ".");
            if damage_resource("health", damage) == 0 { state.outcome = "lost"; }
        }
    } else if state.next == "charge" {
        state.charged = true;
    }
    state.next = next_move(state.charged);
    state
}

fn rolled(check) { " (" + check.score + " against " + check.target + ")" }
