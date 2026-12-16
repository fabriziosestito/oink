EXTERNAL roll_check(ability, difficulty, tags, modifier, dice)
VAR o = ""
-> start
=== start ===
Ten **choices** wait here, and *some of them lean a little* to the right. A **bo**ld word has _two_ faces.
+ [Choice number 1]
    -> pic
+ [Choice number 2]
    -> dice
+ [Choice number 3]
    -> long
+ [Choice number 4]
    -> start
+ [Choice number 5]
    -> start
+ [Choice number 6]
    -> start
+ [Choice number 7]
    -> start
+ [Choice number 8]
    -> start
+ [Choice number 9]
    -> start
+ [Choice number 10]
    -> start
=== pic ===
# mode: image
# image: art/bad.png
# alt: a torn page
The picture of this scene is damaged.
+ [Back] -> start
=== dice ===
# dice: overlay
Five dice roll.
~ o = roll_check("climb", 12, "", 0, "pool")
+ [Back] -> start
=== long ===
Paragraph 1 of the long ending, with words for two lines.
Paragraph 2 of the long ending, with words for two lines.
Paragraph 3 of the long ending, with words for two lines.
Paragraph 4 of the long ending, with words for two lines.
Paragraph 5 of the long ending, with words for two lines.
Paragraph 6 of the long ending, with words for two lines.
Paragraph 7 of the long ending, with words for two lines.
Paragraph 8 of the long ending, with words for two lines.
Paragraph 9 of the long ending, with words for two lines.
Paragraph 10 of the long ending, with words for two lines.
Paragraph 11 of the long ending, with words for two lines.
Paragraph 12 of the long ending, with words for two lines.
Paragraph 13 of the long ending, with words for two lines.
Paragraph 14 of the long ending, with words for two lines.
-> END
