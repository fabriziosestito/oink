---
title: Character state and scenes
sidebar_position: 3
---

# Character state and scenes

The rulebook defines how a character behaves. The engine holds the live
character in memory. A call such as `add_item()` changes the character at once
and returns `StateChange` records for the UI.

## Character sheet

A character stores these values:

| Value | Stored as |
| --- | --- |
| Characteristics, abilities, and resources | A number for each ID |
| Perks, tags, and environments | A set of IDs |
| Conditions | The remaining scene count for each ID, or no count |
| Inventory | The number of items for each ID |
| Level and experience | One number each |
| Creation points | The points spent and the bonus points from levels |

The fields are private. Use the [Rust API](rust-api.md) or the [Ink API](ink-api.md)
to read and change them. A condition without a count lasts until the story removes
it. Repeated items form a stack.

## Scene boundaries

A call to `end_scene()` marks a scene boundary. Each call advances every timed
condition by one scene. A timed condition with 1 or 0 scenes left expires and
emits `StateChange::ConditionRemoved`.

```ink
EXTERNAL add_condition(id)
EXTERNAL has_condition(id)
EXTERNAL end_scene()

~ add_condition("nicotine_rush")
The conversation takes most of the evening.
* [Leave]
    ~ end_scene()
    -> street

=== street ===
{ has_condition("nicotine_rush"):
    The effect has one scene left.
}
* [Walk home]
    ~ end_scene()
    -> home

=== home ===
{ not has_condition("nicotine_rush"):
    The effect is gone.
}
-> END
```

The sample condition lasts two scenes. Choices, knots, `Engine::choose()`, and
`END` do not advance timed conditions. Call `end_scene()` once on each route
that leaves a scene. Two calls count as two boundaries.

Call `end_scene()` before you add the conditions that belong to the next scene.
A condition without a count stays. An environment stays until the story calls
`clear_environment(id)`. `end_scene()` does not clear the change and check
queues, move the story, or save a file.

## Resource payments

`spend_resource(id, amount)` succeeds only when the full payment leaves the
resource at or above its minimum. A failed payment leaves the resource unchanged
and returns false. A zero payment returns true and emits no record.

`restore_resource(id, amount)` adds `amount`, up to the maximum, and returns
true when the value changed. Both Ink functions reject a negative amount and an
unknown resource. The Rust methods `Character::spend_resource()` and
`Character::restore_resource()` return no `StateChange` records for an invalid
or unaffordable call.

```ink
EXTERNAL spend_resource(id, amount)
EXTERNAL resource(id)

{ spend_resource("focus", 2):
    You keep your thoughts together.
- else:
    You need more focus.
}
Focus remaining: {resource("focus")}.
-> END
```

## State-change records

A `StateChange` record describes a change that already happened. Reading a
record does not apply the change. The enum keeps IDs and values, so the UI can
choose icons, labels, and layout without parsing a sentence.

```rust
pub enum StateChange {
    ItemAdded(String),
    ItemRemoved(String),
    PerkAdded(String),
    PerkRemoved(String),
    ConditionAdded(String),
    ConditionRefreshed(String),
    ConditionRemoved(String),
    EnvironmentEntered(String),
    EnvironmentCleared(String),
    TagAdded(String),
    TagRemoved(String),
    AbilityGranted(String),
    ResourceChanged { id: String, from: i32, to: i32 },
}
```

The `Display` implementation gives each record a default text through
`change.to_string()`. `Engine::take_changes()` returns the change queue and
empties it. Records stay in the queue until the host takes them. A scene
boundary does not empty the queue.

Adding an active condition again with a different duration emits
`StateChange::ConditionRefreshed`. Adding it with the same duration emits no
record. Each player decides which records to show. See
[What the reader sees](checks.md#what-the-reader-sees).

## Story facts and saving

Keep story facts in Ink variables, such as `VAR spoke_with_guard = false`.
An Ink variable can last across scenes and chapters. `StateChange` records are
not story memory. oink has no separate API for world flags.

Bladeink owns the story variables, current choices, and execution position.
oink owns the character sheet, the dice source, and the fight. `Engine::snapshot()`
writes the Bladeink state and the oink state to one JSON save file.
`Engine::restore()` reads the save file back:

```rust
let text = engine.snapshot()?;          // one JSON string
let event = engine.restore(&text)?;     // the scene the save left
```

The save file records its format version. Version 4 holds the story state, the
`Character`, the dice state, the fight state, and the last `Event`. A save file
from another version fails with `EngineError::Save` and leaves the engine
unchanged.

`Engine::restore()` replaces only the state that the save file holds. The engine
keeps the loaded story source, the rulebook, and the Ink function bindings. A
save file must load into an engine with the same bundle. `Engine::restore()`
also clears the pending change and check queues.

A save file keeps the dice repeatable. The restored dice continue the same roll
sequence, so a loaded game follows the same path as the original game.

Each player decides where to keep its saves. See the guides for the
[terminal](../terminal.md#save-and-load), the [Kobo](../kobo.md#save-and-load), and
the [Nintendo 3DS](../3ds.md#save-and-load).
