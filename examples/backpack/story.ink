EXTERNAL add_item(id)
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL check_breakdown(ability, tags, modifier)
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()

-> armoury

=== armoury ===
The door of the old armoury gives way. Your cleaver and your rope are in your backpack, where they help nobody. Open the inventory and take the cleaver in your hand.
* [Search the racks]
    ~ add_item("helmet")
    ~ add_item("mail")
    ~ add_item("lantern")
    ~ add_item("ring")
    You find a helmet, a coat of mail, a lantern, and a ring. Gear counts only while you wear it.
    -> hall
* [Walk on]
    You leave the racks alone.
    -> hall

=== hall ===
{&The hall is long and dark.|The hall waits.}
+ [Weigh your chances]
    Might: {check_breakdown("might", "", 0)}.
    Guard: {check_breakdown("guard", "", 0)}.
    Search: {check_breakdown("search", "", 0)}.
    -> hall
+ [Force the iron chest]
    { roll_check("might", 10, "", 0) == "success":
        The lid bends, and then it opens. It is empty.
    - else:
        The lid does not move.
    }
    -> hall
* [Face the armour at the end of the hall]
    -> fight

=== fight ===
# mode: combat
An empty suit of armour lifts its sword.
~ start_combat("armour")
+ [Fight]
    { combat_outcome() == "won":
        The armour falls apart. Behind it, the sun is rising.
    - else:
        The armour goes back to its place. You do not get up.
    }
    -> END
