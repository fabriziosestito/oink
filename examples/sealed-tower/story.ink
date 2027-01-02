EXTERNAL add_item(id)
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL check_breakdown(ability, tags, modifier)
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
EXTERNAL start_extension(id, argument)
EXTERNAL extension_outcome()

-> studies

=== studies ===
Before the tower, there were years of study. What did you learn?
~ start_extension("studies", "")
+ [Begin]
    ~ add_item("rod")
    ~ add_item("bow")
    -> tower

=== tower ===
The door of the sealed tower gives way. Your rod and your bow are in your backpack, where they help nobody. Open the inventory and take the rod in your hand.
* [Search the wardrobe]
    ~ add_item("hood")
    ~ add_item("robe")
    ~ add_item("ring")
    ~ add_item("potion")
    ~ add_item("potion")
    You find a hood, a robe, a ring, and two small bottles. Gear counts only while you wear it.
    -> hall
* [Walk on]
    You leave the wardrobe alone.
    -> hall

=== hall ===
{&The hall is long and dark.|The hall waits.}
+ [Weigh your chances]
    Sorcery: {check_breakdown("sorcery", "", 0)}.
    Ward: {check_breakdown("ward", "", 0)}.
    Sight: {check_breakdown("sight", "", 0)}.
    -> hall
+ [Light the cold brazier with a spell]
    { roll_check("sorcery", 10, "", 0) == "success":
        Violet flames jump up, burn for a moment, and go out.
    - else:
        A little smoke, and nothing more.
    }
    -> hall
* [Face the armour at the end of the hall]
    -> fight
* [Pick the lock of the side door]
    -> side_door
* [Step in front of the tall mirror]
    -> mirror

=== side_door ===
The side door has an old lock with four pins.
~ start_extension("lockpick", "6")
+ [Play]
    { extension_outcome() == "open":
        ~ add_item("spellbook")
        The lock clicks, and the door swings open. A spellbook lies behind it.
    }
    { extension_outcome() == "broken":
        Your pick snaps. The door stays shut.
    }
    { extension_outcome() == "left":
        You leave the lock alone.
    }
    -> hall

=== mirror ===
Your reflection smiles. You do not. It raises its rod.
~ start_extension("duel", "reflection")
+ [Duel]
    { extension_outcome() == "won":
        The glass cracks from side to side. Now it shows only you.
        -> hall
    }
    { extension_outcome() == "left":
        You step aside, and the mirror is empty.
        -> hall
    }
    The reflection steps out of the frame and leaves you behind the glass.
    -> END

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
