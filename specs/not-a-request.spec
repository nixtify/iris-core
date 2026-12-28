# Sentences that name an entry of a list or a time and ask for no change: a question whether something is done, a wish
# for more of it, an appointment. And one list request with an "und" in it.

# ---- One request with "und" ----

## Schreib Milch und Käse auf die Einkaufsliste
> Schreib Milch und Käse auf die Einkaufsliste
< Milch und Käse
= item "Milch" list=Einkauf open
= item "Käse" list=Einkauf open
= count note 0

## Setz Milch und Eier, and the milk is on the list already
> Setz Milch auf die Einkaufsliste
> Setz Milch und Eier auf die Einkaufsliste
= item "Milch" list=Einkauf open
= item "Eier" list=Einkauf open
= count item 2

## three of them
> Schreib Milch und Käse und Brot auf die Einkaufsliste
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open
= count item 3
= count note 0

## Notier Milch und Käse auf der Einkaufsliste
> Notier Milch und Käse auf der Einkaufsliste
= item "Milch" list=Einkauf open
= item "Käse" list=Einkauf open
= count note 0

## Setz Milch und schreib Käse auf die Einkaufsliste
> Setz Milch auf die Einkaufsliste
> Setz Milch und schreib Käse auf die Einkaufsliste
= item "Milch" list=Einkauf open
= item "Käse" list=Einkauf open

## two lists are two requests
> Setz Käse auf die Einkaufsliste und Socken auf die Packliste
= item "Käse" list=Einkauf open
= item "Socken" list=Pack open

## a timer and an entry are two requests
> Setz einen Timer auf 5 Minuten und Milch auf die Einkaufsliste
= item "Milch" list=Einkauf open
= count item 1
= count timer 1

## a note and an entry are two requests
> Notier dass Anna um 5 kommt und Milch auf die Einkaufsliste
= count note 1
= item "Milch" list=Einkauf open
= count item 1

## the list and a timer behind it
> Schreib Milch und Käse auf die Einkaufsliste und stell einen Timer auf 5 Minuten
= item "Milch" list=Einkauf open
= item "Käse" list=Einkauf open
= count item 2
= count timer 1

## Write milk and cheese on the shopping list
@lang en
> Write milk and cheese on the shopping list
= item "Milk" list=Shopping open
= item "Cheese" list=Shopping open
= count note 0

## Note milk and cheese on the shopping list
@lang en
> Note milk and cheese on the shopping list
= item "Milk" list=Shopping open
= item "Cheese" list=Shopping open
= count note 0

## Write down milk on the shopping list
@lang en
> Write down milk on the shopping list
= item "Milk" list=Shopping open

## Put milk and set a timer
@lang en
> Put milk on the shopping list and set a timer for 5 minutes
= item "Milk" list=Shopping open
= count item 1
= count timer 1

# ---- A question changes nothing ----

## Hast du die Milch gelöscht
> Setz Milch auf die Einkaufsliste
> Hast du die Milch gelöscht
= item "Milch" list=Einkauf open

## Soll ich die Milch löschen
> Setz Milch auf die Einkaufsliste
> Soll ich die Milch löschen
< Auf der Liste Einkauf steht: Milch
= item "Milch" list=Einkauf open

## Did you delete the milk
@lang en
> Put milk on the shopping list
> Did you delete the milk
< On the Shopping list: Milk
= item "Milk" list=Shopping open

## Did I delete the milk from the shopping list
@lang en
> Put milk on the shopping list
> Did I delete the milk from the shopping list
= item "Milk" list=Shopping open

## Is the milk done
@lang en
> Put milk on the shopping list
> Is the milk done
= item "Milk" list=Shopping open

## Steht Käse auf der Einkaufsliste
> Setz Milch auf die Einkaufsliste
> Steht Käse auf der Einkaufsliste
< Auf der Liste Einkauf steht: Milch
= count item 1

## Is milk on the shopping list
@lang en
> Put bread on the shopping list
> Is milk on the shopping list
< On the Shopping list: Bread
= count item 1

## Hast du Käse auf die Einkaufsliste gesetzt
> Setz Milch auf die Einkaufsliste
> Hast du Käse auf die Einkaufsliste gesetzt
= count item 1

## a question about a similar entry offers nothing
@lang en
> Put oat milk on the shopping list
> Did you delete the milk
<! Should I delete
= item "Oat milk" list=Shopping open

## a request behind a question is one
> Setz Milch auf die Einkaufsliste
> Ist gut, lösch die Milch
= count item 0

## Kannst du die Milch löschen
> Setz Milch auf die Einkaufsliste
> Kannst du die Milch löschen
= count item 0

## Can we add milk to the shopping list
@lang en
> Can we add milk to the shopping list
= count item 1

## Can you delete the milk
@lang en
> Put milk on the shopping list
> Can you delete the milk
= count item 0

## Hab die Milch, hak sie ab
> Setz Milch auf die Einkaufsliste
> Hab ich erledigt, hak die Milch ab
= item "Milch" list=Einkauf done

# ---- One entry for another ----

## Ersetz Milch durch Hafermilch
> Setz Milch auf die Einkaufsliste
> Ersetz Milch durch Hafermilch
< Auf der Liste Einkauf steht jetzt Hafermilch statt Milch
= item "Hafermilch" list=Einkauf open
= count item 1

## Tausch die Milch auf der Einkaufsliste gegen Hafermilch
> Setz Milch auf die Einkaufsliste
> Tausch die Milch auf der Einkaufsliste gegen Hafermilch
= item "Hafermilch" list=Einkauf open
= count item 1

## Hafermilch statt Milch
> Setz Milch auf die Einkaufsliste
> Hafermilch statt Milch
= item "Hafermilch" list=Einkauf open
= count item 1

## Setz Hafermilch statt Milch auf die Einkaufsliste
> Setz Milch auf die Einkaufsliste
> Setz Hafermilch statt Milch auf die Einkaufsliste
= item "Hafermilch" list=Einkauf open
= count item 1

## the new one is there already
> Setz Milch auf die Einkaufsliste
> Setz Hafermilch auf die Einkaufsliste
> Ersetz Milch durch Hafermilch
= item "Hafermilch" list=Einkauf open
= count item 1

## Ersetz Milch nicht durch Hafermilch
> Setz Milch auf die Einkaufsliste
> Ersetz Milch nicht durch Hafermilch
= item "Milch" list=Einkauf open
= count item 1

## what is on no list is not replaced
> Setz Brot auf die Einkaufsliste
> Ersetz Milch durch Hafermilch
= item "Brot" list=Einkauf open
= count item 1

## undone
> Setz Milch auf die Einkaufsliste
> Ersetz Milch durch Hafermilch
> Rückgängig
= item "Milch" list=Einkauf open
= count item 1

## Swap milk for oat milk
@lang en
> Put milk on the shopping list
> Swap milk for oat milk
< The list Shopping now says Oat milk instead of Milk
= item "Oat milk" list=Shopping open
= count item 1

## Replace the milk with oat milk
@lang en
> Put milk on the shopping list
> Replace the milk with oat milk
= item "Oat milk" list=Shopping open
= count item 1

## Oat milk instead of milk
@lang en
> Put milk on the shopping list
> Oat milk instead of milk
= item "Oat milk" list=Shopping open
= count item 1

## an alarm at another time is no entry
> Setz Milch auf die Einkaufsliste
> Weck mich um 8 statt um 7
= item "Milch" list=Einkauf open
= alarm 2026-11-11T08:00

# ---- What is said behind the list ----

## Lösch Milch und Brot von der Einkaufsliste, die Eier bleiben
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste
> Lösch Milch und Brot von der Einkaufsliste, die Eier bleiben
< Milch und Brot sind von der Liste gelöscht
= item "Eier" list=Einkauf open
= count item 1

## Hak Milch und Brot auf der Einkaufsliste ab, die Eier bleiben
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste
> Hak Milch und Brot auf der Einkaufsliste ab, die Eier bleiben
= item "Milch" list=Einkauf done
= item "Brot" list=Einkauf done
= item "Eier" list=Einkauf open

## Lösch Milch und Brot von der Einkaufsliste, die hab ich schon
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch Milch und Brot von der Einkaufsliste, die hab ich schon
<! steht
= item "Brot" list=Einkauf open
= count item 2

## Delete milk and bread from the shopping list, the eggs stay
@lang en
> Put milk on the shopping list
> Put bread on the shopping list
> Put eggs on the shopping list
> Delete milk and bread from the shopping list, the eggs stay
= item "Eggs" list=Shopping open
= count item 1

## Hak Milch und Brot auf der Einkaufsliste ab
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Hak Milch und Brot auf der Einkaufsliste ab
= item "Milch" list=Einkauf done
= item "Brot" list=Einkauf done
= count item 0

## Streich Milch und Brot von der Einkaufsliste, lass die Eier drauf
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste
> Streich Milch und Brot von der Einkaufsliste, lass die Eier drauf
= item "Eier" list=Einkauf open
= count item 1

# ---- A request behind the words of a question ----

## hast du kurz zeit setz milch auf die einkaufsliste
> Setz Brot auf die Einkaufsliste
> hast du kurz zeit setz milch auf die einkaufsliste
<! steht: Brot
= count item 2

## Ist gut, setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Ist gut, setz Milch auf die Einkaufsliste
= item "Milch" list=Einkauf open

## Fehlt noch Milch, setz sie auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Fehlt noch Milch, setz sie auf die Einkaufsliste
= count item 2

## when you get a chance add milk to the shopping list
@lang en
> Put bread on the shopping list
> when you get a chance add milk to the shopping list
= count item 2

## have you got a sec add milk to the shopping list
@lang en
> Put bread on the shopping list
> have you got a sec add milk to the shopping list
= count item 2

## do you think you could delete the bread
@lang en
> Put bread on the shopping list
> do you think you could delete the bread
= count item 0

## Have you got a second? Delete the bread
@lang en
> Put bread on the shopping list
> Have you got a second? Delete the bread
= count item 0

## who cares just delete the bread
@lang en
> Put bread on the shopping list
> who cares just delete the bread
= count item 0

# ---- "instead" that replaces nothing ----

## Nimm Reis statt Nudeln auf die Einkaufsliste, and there are no noodles
> Setz Brot auf die Einkaufsliste
> Nimm Reis statt Nudeln auf die Einkaufsliste
= count item 2

## Lösch das Brot statt der Milch renames nothing
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch das Brot statt der Milch
= item "Milch" list=Einkauf open

## Ich will heute Pizza statt Brot renames nothing
> Setz Brot auf die Einkaufsliste
> Ich will heute Pizza statt Brot
= item "Brot" list=Einkauf open

# ---- "replace" takes one entry for one ----

## Ersetz Milch durch Hafermilch und Käse changes nothing
> Setz Milch auf die Einkaufsliste
> Ersetz Milch durch Hafermilch und Käse
< einen Eintrag
= item "Milch" list=Einkauf open
= count item 1

## Ersetz Milch durch Hafermilch und Brot durch Brötchen changes nothing
> Setz Milch und Brot auf die Einkaufsliste
> Ersetz Milch durch Hafermilch und Brot durch Brötchen
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open
= count item 2

## replace milk with oat milk and cheese changes nothing
@lang en
> Put milk on the shopping list
> Replace milk with oat milk and cheese
< one entry
= item "Milk" list=Shopping open
= count item 1

## Ersetz Milch durch etwas anderes changes nothing
> Setz Milch auf die Einkaufsliste
> Ersetz Milch durch etwas anderes
= item "Milch" list=Einkauf open

## replace milk with something else changes nothing
@lang en
> Put milk on the shopping list
> Replace milk with something else
= item "Milk" list=Shopping open

## Ersetz Milch durch Hafermilch still replaces
> Setz Milch auf die Einkaufsliste
> Ersetz Milch durch Hafermilch
= item "Hafermilch" list=Einkauf open
= count item 1

## Hab ich die Eier schon reads the list
> Setz Eier auf die Einkaufsliste
> Hab ich die Eier schon
= item "Eier" list=Einkauf open

## Ersetz Milch durch das andere changes nothing
> Setz Milch auf die Einkaufsliste
> Ersetz Milch durch das andere
= item "Milch" list=Einkauf open

## Ersetz Milch durch Hafermilch oder Sojamilch changes nothing
> Setz Milch auf die Einkaufsliste
> Ersetz Milch durch Hafermilch oder Sojamilch
< einen Eintrag
= item "Milch" list=Einkauf open

## replace milk with the other one changes nothing
@lang en
> Put milk on the shopping list
> Replace milk with the other one
= item "Milk" list=Shopping open

## replace milk with oat milk or soy milk changes nothing
@lang en
> Put milk on the shopping list
> Replace milk with oat milk or soy milk
= item "Milk" list=Shopping open

## Ersetz Milch durch eine andere Milch changes nothing
> Setz Milch auf die Einkaufsliste
> Ersetz Milch durch eine andere Milch
= item "Milch" list=Einkauf open

## replace milk with another milk changes nothing
@lang en
> Put milk on the shopping list
> Replace milk with another milk
= item "Milk" list=Shopping open
