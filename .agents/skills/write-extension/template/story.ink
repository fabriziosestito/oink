EXTERNAL add_item(id)
EXTERNAL start_extension(id, argument)
EXTERNAL extension_outcome()

~ add_item("knife")
~ add_item("cloak")
-> inn

=== inn ===
The inn is warm. A stranger shakes a cup of dice.
+ [Play]
    -> table
+ [Leave]
    You go out into the rain.
    -> END

=== table ===
The stranger pushes the cup to you.
~ start_extension("dice-game", "12")
+ [Play]
    { extension_outcome():
    - "won": The stranger counts out five coins.
    - "lost": The stranger takes your coin.
    - else: You push the cup back.
    }
    -> inn
