---
title: Character state and scenes
sidebar_position: 3
---

# Character state and scenes

The rulebook defines character behavior. The engine owns the live character
instance in memory. Calls such as `add_item()` change it immediately and return
structured records for the UI.

## Character sheet

The current character stores these values:

```rust
pub struct Character {
    characteristics: BTreeMap<String, i32>,
    abilities: BTreeMap<String, i32>,
    perks: BTreeSet<String>,
    conditions: BTreeMap<String, Option<u32>>,
    inventory: BTreeMap<String, u32>,
    tags: BTreeSet<String>,
    environments: BTreeSet<String>,
    resources: BTreeMap<String, i32>,
}
```

The fields are private. Use the [Rust API](rust-api.md) or the [Ink API](ink-api.md)
to read and change them. Conditions store remaining scene counts; `None` means
the condition lasts until removed. The inventory maps each item ID to its
count, so repeated items form a stack. Environments are stored here today even
though they describe the environment.

## Scene boundaries

The writer defines a scene boundary with `end_scene()`.
Each call advances all timed conditions by one scene. A remaining duration of
1 or 0 expires and emits `StateChange::ConditionRemoved`.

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
`END` do not advance durations by themselves. Call `end_scene()` once on each
route that leaves a scene. Two calls count as two boundaries.

Call it before applying conditions that belong to the next scene.
Permanent conditions remain. Environments also remain until `clear_environment(id)`
is called. `end_scene()` does not clear queues, move the story, or save a file.

## Resource payments

`spend_resource(id, amount)` succeeds only when the full payment leaves the
resource at or above its minimum. Failure leaves it unchanged and returns false.
A zero payment returns true and emits no record.

`restore_resource(id, amount)` adds up to the maximum and returns whether the
value changed. Both Ink functions reject negative amounts and unknown resources.
The Rust character methods return no changes for invalid or unaffordable operations.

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

`StateChange` describes a mutation that already happened. It does not apply
the mutation when read. The enum preserves IDs and values so the UI can choose
icons, labels, and layout without parsing a sentence.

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

`Display` supplies default text through `change.to_string()`.
`Engine::take_changes()` returns and empties the queue. Records accumulate until
the host drains them; the queue does not reset at scene boundaries.
Re-adding an active condition with a different duration emits
`StateChange::ConditionRefreshed`; the same duration emits nothing.
The terminal player prints check records and state-change notices under each scene.
It also records the notices in the session log, a ring buffer capped at a
fixed 50 entries. The `l` key opens the log panel, which lists the entries
newest first.

## Story facts and saving

Use Ink variables for facts such as `VAR spoke_with_guard = false`.
They can last across scenes and chapters. `StateChange` notices are not story
memory, and oink has no separate world-flags API today.

Bladeink owns the story variables, current choices, and execution position.
Oink owns the character sheet and the dice source. `Engine::snapshot()` writes
all four to one JSON save file, and `Engine::restore()` reads it back:

```rust
let text = engine.snapshot()?;          // one JSON string
let event = engine.restore(&text)?;     // the scene the save left
```

The file is a versioned envelope. Version 4 holds the story state, the
`Character`, the dice state, the fight state, and the last `Event`. A file from another version
fails with `EngineError::Save` and leaves the engine unchanged. Restoring
replaces only story and character state: the engine keeps the loaded story
source, the rulebook, and the Ink function bindings, so a save must load with
the same bundle. Pending change and check queues are cleared.

A save keeps the dice repeatable. The restored dice continue the same roll
sequence when the engine set a seed, so a loaded game follows the same path as
the original. The terminal player saves to numbered slots in a `saves`
directory beside the bundle: `saves/slot-1.json`, `saves/slot-2.json`, and
`saves/slot-3.json`. Each file holds the engine save and the active map of the
map page. The player keeps three fixed slots. Press `m` to open the
menu. Each slot has a save row and a load row. A save stays in the menu and reports its slot; a load
returns to the restored scene. A failed save or load reports a message and
keeps the menu open.
