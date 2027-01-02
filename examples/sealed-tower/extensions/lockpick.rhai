// A lock with hidden pin heights. The reader sets the pins and tries the lock,
// and the pick tells how many pins sit right, but not which ones.
//
// State:
//   secret, heights: one height from 1 to 3 for each pin
//   tries, most:     the tries that are left, and the tries at the start
//   log:             what each try told
//   outcome:         "open", "broken", or "left", which ends the game

fn pins() { 4 }
fn highest() { 3 }

// The story passes the number of tries. A good eye adds two.
fn start(state, hero, argument) {
    let tries = parse_int(argument);
    let log = [];
    if roll_check("sight", 9, "lock", 0).success {
        tries += 2;
        log.push("You see how the lock is built, and get two more tries.");
    }
    let secret = [];
    let heights = [];
    for pin in 0..pins() {
        secret.push(roll(highest()));
        heights.push(1);
    }
    #{ secret: secret, heights: heights, tries: tries, most: tries, log: log }
}

fn view(state, hero) {
    let hint = text("Push the pins to their heights, then try the lock. You feel how many sit right, but not which.");
    hint.dim = true;
    let parts = [hint, lock(state), bar("Tries", state.tries, state.most)];
    for line in state.log { parts.push(text(line)); }
    parts.push(button("Try the lock", "try"));
    parts.push(button("Leave it", "leave"));
    column(parts)
}

fn lock(state) {
    let pieces = [];
    for pin in 0..pins() {
        let height = state.heights[pin];
        if height < highest() {
            let shaft = piece(pin * 2, 0, 1, highest() - height, "");
            shaft.dim = true;
            shaft.image = "art/spring-" + (highest() - height) + ".png";
            pieces.push(shaft);
        }
        let metal = piece(pin * 2, highest() - height, 1, height, ["A", "B", "C", "D"][pin] + height);
        metal.image = "art/pin-" + height + ".png";
        metal.action = "push:" + pin;
        pieces.push(metal);
    }
    board(pins() * 2 - 1, highest(), pieces)
}

fn input(state, hero, action) {
    if action == "leave" {
        state.outcome = "left";
    } else if action == "try" {
        state = attempt(state);
    } else {
        let pin = parse_int(action.split(":")[1]);
        state.heights[pin] = state.heights[pin] % highest() + 1;
    }
    state
}

fn attempt(state) {
    let right = 0;
    let tried = "";
    for pin in 0..pins() {
        if state.heights[pin] == state.secret[pin] { right += 1; }
        tried += state.heights[pin] + " ";
    }
    state.tries -= 1;
    state.log.push(tried + "- " + right + " right");
    if right == pins() {
        state.outcome = "open";
    } else if state.tries == 0 {
        state.outcome = "broken";
    }
    state
}
