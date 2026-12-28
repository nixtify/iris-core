# A "not" beside the request: what stays ("Lass die Milch drauf, lösch das Brot"), what is ruled out ("…, keine Eier"),
# what is said before it ("Kein Problem, …"), and answers to "Auf welche Liste?" that name none.

# ---- What stays ----

## Lass die Milch drauf, lösch nur das Brot
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lass die Milch drauf, lösch nur das Brot
= count item 1
= item "Milch" list=Einkauf

## Lass die Milch auf der Liste, lösch das Brot
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lass die Milch auf der Liste, lösch das Brot
= count item 1
= item "Milch" list=Einkauf

## Lösch das Brot, die Milch bleibt drauf
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch das Brot, die Milch bleibt drauf
= count item 1
= item "Milch" list=Einkauf

## Lösch das Brot und behalte die Milch
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch das Brot und behalte die Milch
= count item 1
= item "Milch" list=Einkauf

## Lass die Milch drauf und lösch das Brot
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lass die Milch drauf und lösch das Brot
= count item 1
= item "Milch" list=Einkauf

## Lass die Milch, hak das Brot ab
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lass die Milch, hak das Brot ab
< Brot ist abgehakt

## Lass die Milch drauf
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lass die Milch drauf
= count item 2

## Lass die Milch auf der Liste
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lass die Milch auf der Liste
= count item 2

## Keep the milk, delete only the bread
@lang en
> Put milk on the shopping list
> Put bread on the shopping list
> Keep the milk, delete only the bread
= count item 1
= item "Milk" list=Shopping

## Remove the bread, leave the milk
@lang en
> Put milk on the shopping list
> Put bread on the shopping list
> Remove the bread, leave the milk
= count item 1
= item "Milk" list=Shopping

## Lass die Milch drauf, lösch das Brot und die Eier
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste
> Lass die Milch drauf, lösch das Brot und die Eier
= count item 1
= item "Milch" list=Einkauf

## Lass die Milch und das Brot drauf, lösch die Eier
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste
> Lass die Milch und das Brot drauf, lösch die Eier
= count item 2
= item "Milch" list=Einkauf
= item "Brot" list=Einkauf

## Die Milch und das Brot bleiben, lösch die Eier
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste
> Die Milch und das Brot bleiben, lösch die Eier
= count item 2
= item "Milch" list=Einkauf
= item "Brot" list=Einkauf

## Lösch die Eier, die Milch und das Brot bleiben
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste
> Lösch die Eier, die Milch und das Brot bleiben
= count item 2
= item "Milch" list=Einkauf
= item "Brot" list=Einkauf

## Behalte die Milch und das Brot und lösch die Eier
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste
> Behalte die Milch und das Brot und lösch die Eier
= count item 2
= item "Milch" list=Einkauf
= item "Brot" list=Einkauf

## Lösch die Eier und behalte die Milch und das Brot
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste
> Lösch die Eier und behalte die Milch und das Brot
= count item 2
= item "Milch" list=Einkauf
= item "Brot" list=Einkauf

## Die Milch und das Brot bleiben und lösch die Eier
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste
> Die Milch und das Brot bleiben und lösch die Eier
= count item 2
= item "Milch" list=Einkauf
= item "Brot" list=Einkauf

## Behalte die Milch, das Brot, lösch die Eier
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste
> Behalte die Milch, das Brot, lösch die Eier
= count item 2
= item "Milch" list=Einkauf
= item "Brot" list=Einkauf

## Lösch das Brot und lass die Milch weg: this is no "stays"
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch das Brot und lass die Milch weg
= kind question
= count item 2

## Leave out the milk, delete the bread
@lang en
> Put milk on the shopping list
> Put bread on the shopping list
> Leave out the milk, delete the bread
= kind question
= count item 2

## Setz Alles bleibt auf die Liste Filme
> Setz Alles bleibt auf die Liste Filme
= item "Alles bleibt" list=Filme

## Setz Eier auf die Einkaufsliste, die Milch bleibt
> Setz Milch auf die Einkaufsliste
> Setz Eier auf die Einkaufsliste, die Milch bleibt
< Eier steht auf der Liste Einkauf
= count item 2

# ---- What is not to be put on the list ----

## Setz Käse auf die Liste Einkauf, keine Eier
> Setz Käse auf die Liste Einkauf, keine Eier
= kind done
= count item 1
= item "Käse" list=Einkauf

## Setz Käse auf die Einkaufsliste, keine Eier
> Setz Käse auf die Einkaufsliste, keine Eier
= kind done
= count item 1
= item "Käse" list=Einkauf

## Setz Käse auf die Einkaufsliste, aber keine Eier
> Setz Käse auf die Einkaufsliste, aber keine Eier
= kind done
= count item 1
= item "Käse" list=Einkauf

## Setz Käse und keine Eier auf die Einkaufsliste
> Setz Käse und keine Eier auf die Einkaufsliste
= kind done
= count item 1
= item "Käse" list=Einkauf

## Setz Käse auf die Einkaufsliste, nicht vergessen
> Setz Käse auf die Einkaufsliste, nicht vergessen
= kind done
= count item 1
= item "Käse" list=Einkauf

## Setz Käse auf die Liste, keine Eier
> Setz Käse auf die Liste, keine Eier
< Auf welche Liste
> Einkaufsliste
= count item 1
= item "Käse" list=Einkauf

## Setz Käse auf die Liste keine Eier (no comma)
> Setz Milch auf die Einkaufsliste
> Setz Käse auf die Liste keine Eier
= kind question
= count item 1

## Setz keine Eier auf die Einkaufsliste
> Setz keine Eier auf die Einkaufsliste
< Soll wirklich „Keine Eier“
= count item 0

## Nein, keine Eier auf die Einkaufsliste
> Nein, keine Eier auf die Einkaufsliste
< Soll wirklich „Keine Eier“
= count item 0

## Put cheese on the shopping list but no eggs
@lang en
> Put cheese on the shopping list but no eggs
= count item 1
= item "Cheese" list=Shopping

## Add eggs to the shopping list and don't forget the cheese
@lang en
> Add eggs to the shopping list and don't forget the cheese
= count item 2

## Setz Milch auf die Einkaufsliste, nein, Brot
> Setz Milch auf die Einkaufsliste, nein, Brot
< was du ändern möchtest
= count item 0

# ---- "Auf welche Liste?" ----

## Nirgends
> Setz Käse auf die Liste
> Nirgends
= kind done
= count item 0

## Nirgendwohin
> Setz Käse auf die Liste
> Nirgendwohin
= kind done
= count item 0

## Egal
> Setz Käse auf die Liste
> Egal
< Käse steht auf der Liste Einkauf
= item "Käse" list=Einkauf

## Ist mir egal
> Setz Käse auf die Liste
> Ist mir egal
< Käse steht auf der Liste Einkauf
= item "Käse" list=Einkauf

## Such dir eine aus
> Setz Käse auf die Liste
> Such dir eine aus
< Käse steht auf der Liste Einkauf
= item "Käse" list=Einkauf

## Beide
> Setz Käse auf die Liste
> Beide
< Auf welche Liste
= count item 0
> Baumarkt
= item "Käse" list=Baumarkt

## Welche gibt es
> Setz Käse auf die Liste
> Welche gibt es
< Auf welche Liste
= count item 0
> Baumarkt
= item "Käse" list=Baumarkt

## Hä
> Setz Käse auf die Liste
> Hä
< Auf welche Liste
= count item 0
> Baumarkt
= item "Käse" list=Baumarkt

## I don't care
@lang en
> Put cheese on the list
> I don't care
= item "Cheese" list=Shopping

## Both
@lang en
> Put cheese on the list
> Both
= kind question
= count item 0

# ---- What is said before the request ----

## Kein Problem, stell einen Timer auf 5 Minuten
> Kein Problem, stell einen Timer auf 5 Minuten
= timer "Timer" 300s

## Kein Problem stell einen Timer auf 5 Minuten (no comma)
> Kein Problem stell einen Timer auf 5 Minuten
= timer "Timer" 300s

## Macht nichts, erinnere mich um 18 Uhr an Oma
> Macht nichts, erinnere mich um 18 Uhr an Oma
= reminder "Oma" 2026-11-10T18:00

## Nicht schlecht, setz Milch auf die Einkaufsliste
> Nicht schlecht, setz Milch auf die Einkaufsliste
= count item 1
= item "Milch" list=Einkauf

## Keine Ahnung, stell einen Timer auf 10 Minuten
> Keine Ahnung, stell einen Timer auf 10 Minuten
= timer "Timer" 600s

## No problem, set a timer for 10 minutes
@lang en
> No problem, set a timer for 10 minutes
= timer "Timer" 600s

## it is kept in what is written down
> Notiere: Kein Problem, alles gut
= count note 1
< Kein Problem

## and in the answer to a question
> Notiz erstellen
> Kein Problem, alles gut
= count note 1
< Kein Problem

# ---- A name within another name ----

## Lösch die rote Paprika: not the other one too
@item "Paprika" Einkauf
@item "Rote Paprika" Einkauf
> Lösch die rote Paprika
< Rote Paprika ist von der Liste gelöscht
= count item 1
= item "Paprika" list=Einkauf

## Lösch die rote Paprika, die Paprika bleibt
@item "Paprika" Einkauf
@item "Rote Paprika" Einkauf
> Lösch die rote Paprika, die Paprika bleibt
= count item 1
= item "Paprika" list=Einkauf

## Lösch die Paprika, die rote Paprika bleibt
@item "Paprika" Einkauf
@item "Rote Paprika" Einkauf
> Lösch die Paprika, die rote Paprika bleibt
= count item 1
= item "Rote Paprika" list=Einkauf

## Behalte den Käse und lösch den Bio Käse
@item "Käse" Einkauf
@item "Bio Käse" Einkauf
> Behalte den Käse und lösch den Bio Käse
= count item 1
= item "Käse" list=Einkauf

## Lösch Paprika und rote Paprika: both are named
@item "Paprika" Einkauf
@item "Rote Paprika" Einkauf
> Lösch die Paprika und die rote Paprika
= count item 0

## the same name on another list stays
@item "Paprika" Einkauf
@item "Rote Paprika" Grillen
> Lösch die rote Paprika
= count item 1
= item "Paprika" list=Einkauf

## Hak die rote Paprika ab
@item "Paprika" Einkauf
@item "Rote Paprika" Einkauf
> Hak die rote Paprika ab
= item "Paprika" open
= item "Rote Paprika" done

## Keep the milk and delete the oat milk
@lang en
@item "Milk" Shopping
@item "Oat milk" Shopping
> Keep the milk and delete the oat milk
= count item 1
= item "Milk" list=Shopping

## Delete the oat milk, the milk stays
@lang en
@item "Milk" Shopping
@item "Oat milk" Shopping
> Delete the oat milk, the milk stays
= count item 1
= item "Milk" list=Shopping

# ---- Names that sound like "not" or "keep" ----

## "keep cups" are no request to keep something
@lang en
> Put wine and keep cups on the shopping list
= count item 2
= item "Keep cups" list=Shopping

## leave in conditioner
@lang en
> Put shampoo and leave in conditioner on the shopping list
= count item 2

## what is on the list and stays is none of what is added
@lang en
@item "Bread" Shopping
> Put wine on the shopping list and keep the bread
= count item 2
= item "Wine" list=Shopping

## no salt crackers: asked, not left out in silence
@lang en
> Put wine and no salt crackers on the shopping list
= kind question
= count item 0
