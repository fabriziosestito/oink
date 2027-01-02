// A game that the story opens: throw dice up to a limit, and beat the stranger.
// The argument is the limit.

fn start(state, hero, argument) {
    #{ limit: parse_int(argument), dice: [], said: "You throw first." }
}

fn sum(dice) { dice.reduce(|total, die| total + die, 0) }

fn view(state, hero) {
    let pieces = [];
    for (die, index) in state.dice {
        pieces.push(piece(index * 2, 0, 2, 2, "" + die));
    }
    let parts = [
        text(state.said),
        bar("Your dice", sum(state.dice), state.limit),
    ];
    if pieces.len() > 0 { parts.push(board(24, 2, pieces)); }
    if hero.resources.coins.value > 0 { parts.push(button("Throw a die", "throw")); }
    if state.dice.len() > 0 { parts.push(button("Stop", "stop")); }
    parts.push(button("Leave the table", "leave"));
    column(parts)
}

fn input(state, hero, action) {
    if action == "leave" {
        state.outcome = "left";
    } else if action == "throw" {
        state.dice.push(roll(6));
        state.said = "You threw " + state.dice[-1] + ".";
        if sum(state.dice) > state.limit { state.outcome = pay(); }
    } else if roll(6) + roll(6) >= sum(state.dice) {
        state.outcome = pay();
    } else {
        restore_resource("coins", 5);
        state.outcome = "won";
    }
    state
}

// A function gets a copy of the state, so it returns what changes.
fn pay() {
    spend_resource("coins", 1);
    "lost"
}
