# "Lösch die Milch nicht" deletes nothing: a "not" in requests to lists, notes, the phone, and in answers to a question.
# Timers, alarms and reminders are in not.spec and not-unclear.spec; every action there is, in
# crates/iris-cli/tests/refused_actions.rs. Clock of every case: Tuesday 2026-11-10, 16:00, Europe/Berlin.

# ---- Lists: nothing goes away ----

## Lösch die Milch nicht
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch die Milch nicht
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Die Milch nicht löschen
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Die Milch nicht löschen
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Nein, lösch die Milch nicht
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Nein, lösch die Milch nicht
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Nein, die Milch nicht löschen
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Nein, die Milch nicht löschen
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Nein, streich die Milch nicht
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Nein, streich die Milch nicht
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Nein, nimm die Milch nicht von der Liste
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Nein, nimm die Milch nicht von der Liste
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Nein, die Milch nicht streichen
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Nein, die Milch nicht streichen
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Entferne die Milch bitte nicht
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Entferne die Milch bitte nicht
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Lösche keine Milch
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösche keine Milch
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Du sollst die Milch nicht löschen
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Du sollst die Milch nicht löschen
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Hak die Milch nicht ab
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Hak die Milch nicht ab
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Leer die Einkaufsliste nicht
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Leer die Einkaufsliste nicht
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Nein, die Einkaufsliste nicht leeren
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Nein, die Einkaufsliste nicht leeren
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Lösch nichts von der Einkaufsliste
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch nichts von der Einkaufsliste
< an deinen Listen nichts geändert
= kind done
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Nein, nur die Milch nicht löschen
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Nein, nur die Milch nicht löschen
< nichts geändert
= kind question
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Lösche nicht alles von der Einkaufsliste
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösche nicht alles von der Einkaufsliste
< nichts geändert
= kind question
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Hak nicht alles ab
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Hak nicht alles ab
< nichts geändert
= kind question
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Lösch die Milch nicht, sondern das Brot
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch die Milch nicht, sondern das Brot
< nichts geändert
= kind question
= item "Milch" list=Einkauf open
= item "Brot" list=Einkauf open

## Don't delete the milk
@lang en
> Add milk to the shopping list
> Add bread to the shopping list
> Don't delete the milk
< not changed your lists
= kind done
= item "Milk" list=Shopping open
= item "Bread" list=Shopping open

## No, do not delete the milk
@lang en
> Add milk to the shopping list
> Add bread to the shopping list
> No, do not delete the milk
< not changed your lists
= kind done
= item "Milk" list=Shopping open
= item "Bread" list=Shopping open

## Never delete the milk
@lang en
> Add milk to the shopping list
> Add bread to the shopping list
> Never delete the milk
< not changed your lists
= kind done
= item "Milk" list=Shopping open
= item "Bread" list=Shopping open

## Don't take the milk off the list
@lang en
> Add milk to the shopping list
> Add bread to the shopping list
> Don't take the milk off the list
< not changed your lists
= kind done
= item "Milk" list=Shopping open
= item "Bread" list=Shopping open

## Don't check off the milk
@lang en
> Add milk to the shopping list
> Add bread to the shopping list
> Don't check off the milk
< not changed your lists
= kind done
= item "Milk" list=Shopping open
= item "Bread" list=Shopping open

## Don't clear the shopping list
@lang en
> Add milk to the shopping list
> Add bread to the shopping list
> Don't clear the shopping list
< not changed your lists
= kind done
= item "Milk" list=Shopping open
= item "Bread" list=Shopping open

## Don't tick everything off
@lang en
> Add milk to the shopping list
> Add bread to the shopping list
> Don't tick everything off
< not changed anything
= kind question
= item "Milk" list=Shopping open
= item "Bread" list=Shopping open

# ---- Lists: nothing is added ----

## Setz Eier nicht auf die Einkaufsliste
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Setz Eier nicht auf die Einkaufsliste
< an deinen Listen nichts geändert
= count item 2

## Eier nicht auf die Einkaufsliste setzen
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Eier nicht auf die Einkaufsliste setzen
< an deinen Listen nichts geändert
= count item 2

## Ich muss keine Eier kaufen
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Ich muss keine Eier kaufen
< an deinen Listen nichts geändert
= count item 2

## Pack nichts auf die Liste
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Pack nichts auf die Liste
< an deinen Listen nichts geändert
= count item 2

## Don't add eggs to the shopping list
@lang en
> Add milk to the shopping list
> Add bread to the shopping list
> Don't add eggs to the shopping list
< not changed your lists
= count item 2

# "keine Eier" can be what is meant, or the name of an entry: it is asked

## no
> Setz keine Eier auf die Einkaufsliste
< Soll wirklich „Keine Eier“ auf die Liste?
= kind question
= count item 0
> Nein
= count item 0

## yes
> Setz nicht so scharfe Paprika auf die Einkaufsliste
= kind question
> Ja
= item "Nicht so scharfe Paprika" list=Einkauf

## yes, and the list is still asked for
> Setz Brot auf die Einkaufsliste
> Setz Schrauben auf die Baumarktliste
@advance 700s
> Setz keine Nägel auf die Liste
= kind question
> Ja
< Auf welche Liste?
> Baumarkt
= item "Keine Nägel" list=Baumarkt

## yes
@lang en
> Add no sugar jam to the shopping list
< Do you really want “No sugar jam” on the list?
> Yes
= item "No sugar jam" list=Shopping

# ---- Lists: a "not" that belongs to the name, or denies nothing ----

## Schreib nicht vergessen: Milch auf die Liste Einkauf
> Schreib nicht vergessen: Milch auf die Liste Einkauf
= kind done
= item "Nicht vergessen Milch" list=Einkauf

## Setz Nein danke auf die Einkaufsliste
> Setz Nein danke auf die Einkaufsliste
= item "Nein danke" list=Einkauf

## Lösche nicht vergessen Tee
> Setz nicht vergessen Tee auf die Einkaufsliste
> Lösche nicht vergessen Tee
= count item 0

## Nein, setz Eier auf die Einkaufsliste
> Nein, setz Eier auf die Einkaufsliste
= count item 1
= item "Eier" list=Einkauf

## Nein, lösch die Milch
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Nein, lösch die Milch
< Milch ist von der Liste gelöscht
= count item 1

## Lösch die Milch, die brauche ich nicht mehr
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch die Milch, die brauche ich nicht mehr
< Milch ist von der Liste gelöscht
= count item 1

## Lösch die Milch, die brauchen wir nicht
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch die Milch, die brauchen wir nicht
< Milch ist von der Liste gelöscht
= count item 1

## Lösch die Milch, vergiss es nicht
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch die Milch, vergiss es nicht
< Milch ist von der Liste gelöscht
= count item 1

## No, delete the milk
@lang en
> Add milk to the shopping list
> Add bread to the shopping list
> No, delete the milk
< Milk is off the list
= count item 1

## Delete the milk, we don't need it
@lang en
> Add milk to the shopping list
> Add bread to the shopping list
> Delete the milk, we don't need it
< Milk is off the list
= count item 1

## No, add eggs to the shopping list
@lang en
> No, add eggs to the shopping list
= count item 1
= item "Eggs" list=Shopping

# ---- Notes ----

## Lösche die Notiz Garage nicht
> Notiere Garage aufräumen
> Lösche die Notiz Garage nicht
< an deinen Notizen nichts geändert
= count note 1

## Lösch meine Notizen nicht
> Notiere Garage aufräumen
> Lösch meine Notizen nicht
< an deinen Notizen nichts geändert
= count note 1

## Nein, die Notiz nicht löschen
> Notiere Garage aufräumen
> Nein, die Notiz nicht löschen
< an deinen Notizen nichts geändert
= count note 1

## Nein, lösche die Notiz Garage nicht
> Notiere Garage aufräumen
> Nein, lösche die Notiz Garage nicht
< an deinen Notizen nichts geändert
= count note 1

## Notier das nicht
> Notiere Garage aufräumen
> Notier das nicht
< an deinen Notizen nichts geändert
= count note 1

## Notiere nichts
> Notiere Garage aufräumen
> Notiere nichts
< an deinen Notizen nichts geändert
= count note 1

## Mach keine Notiz über Oma
> Notiere Garage aufräumen
> Mach keine Notiz über Oma
< an deinen Notizen nichts geändert
= count note 1

## Don't delete the note garage
@lang en
> Note clean the garage
> Don't delete the note garage
< not changed your notes
= count note 1

## Delete no notes
@lang en
> Note clean the garage
> Delete no notes
< not changed your notes
= count note 1

## Don't note that Anna called
@lang en
> Note clean the garage
> Don't note that Anna called
< not changed your notes
= count note 1

## Take no notes
@lang en
> Note clean the garage
> Take no notes
< not changed your notes
= count note 1

## Notiere Anna kommt nicht
> Notiere Anna kommt nicht
< Notiert: „Anna kommt nicht“
= count note 1

## Notiz: Kein Zucker für Papa
> Notiz: Kein Zucker für Papa
< Notiert: „Kein Zucker für Papa“
= count note 1

## Notiere nicht vergessen Müll rausbringen
> Notiere nicht vergessen Müll rausbringen
< Notiert: „Nicht vergessen Müll rausbringen“
= count note 1

## Nein, notiere Oma anrufen
> Nein, notiere Oma anrufen
< Notiert: „Oma anrufen“
= count note 1

## Note that mom does not like nuts
@lang en
> Note that mom does not like nuts
< Noted: “Mom does not like nuts”
= count note 1

## Take a note: Anna is not coming
@lang en
> Take a note: Anna is not coming
< Noted: “Anna is not coming”
= count note 1

## Lösche die Notiz kein Zucker
> Notiere Kein Zucker für Papa
> Lösche die Notiz kein Zucker
< Soll ich die Notiz „Kein Zucker für Papa“ löschen?
> Ja
= count note 0

# ---- Answers to a question: what is ruled out is not taken ----

## alarm
> Weck mich
> Nicht um 7
= kind question
= alarms 0
> Um 8
= alarm 2026-11-11T08:00

## reminder
> Erinnere mich an Oma
> Nicht um 18 Uhr
= kind question
= count reminder 0
> Um 19 Uhr
= reminder "Oma" 2026-11-10T19:00

## moving
> Erinnere mich um 18 Uhr an Oma
> Verschiebe die Erinnerung an Oma
> Nicht auf 19 Uhr
= kind question
> Auf 20 Uhr
= reminder "Oma" 2026-11-10T20:00

## timer
> Stell einen Timer
> Nicht 5 Minuten
= kind question
= count timer 0

## the other time is given with it
> Erinnere mich an Oma
> Nicht um 18 Uhr sondern um 19 Uhr
= count reminder 0

## a "not" in another note does not explain this one
> Notiere Anna kommt nicht
> Notiere Garage
> Lösche die Notiz Garage nicht
< nichts geändert
= count note 2
> Lösche die Notiz Anna kommt nicht
= kind done
= count note 1
= note "Garage"

## a reminder with a "not" in its name is moved
> Erinnere mich morgen um 9 daran, nicht zu rauchen
> Erinnere mich morgen um 10 an Milch
> Verschiebe die Erinnerung auf 20 Uhr
= kind question
> Nicht Milch
< nichts geändert
> Verschiebe die Erinnerung auf 20 Uhr
> Nicht zu rauchen
= kind done
= count reminder 2

# ---- "not this, but that": only what is named behind the comma ----

## Lösch die Milch nicht, lösch das Brot
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch die Milch nicht, lösch das Brot
= kind done
= item "Milch" list=Einkauf
= count item 1

## Lösch nicht die Milch, streich das Brot
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch nicht die Milch, streich das Brot
= kind done
= item "Milch" list=Einkauf
= count item 1

## Lösch nicht die Milch, sondern lösch das Brot
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch nicht die Milch, sondern lösch das Brot
= kind done
= item "Milch" list=Einkauf
= count item 1

## Nein, nicht die Milch, lösch das Brot
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Nein, nicht die Milch, lösch das Brot
= kind done
= item "Milch" list=Einkauf
= count item 1

## ticked off
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Hak die Milch nicht ab, hak das Brot ab
< Brot ist abgehakt

## Don't delete the milk, delete the bread
@lang en
> Put milk on the shopping list
> Put bread on the shopping list
> Don't delete the milk, delete the bread
= kind done
= item "Milk" list=Shopping
= count item 1

## No, not the milk, delete the bread
@lang en
> Put milk on the shopping list
> Put bread on the shopping list
> No, not the milk, delete the bread
= kind done
= item "Milk" list=Shopping
= count item 1

## asks: Lösch die Milch nicht, setz Käse auf die Einkaufsliste
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch die Milch nicht, setz Käse auf die Einkaufsliste
< nichts geändert
= kind question
= count item 2

## asks: Lösch nicht alles, lösch die Milch
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch nicht alles, lösch die Milch
< nichts geändert
= kind question
= count item 2

## asks: Leere die Einkaufsliste nicht, lösch das Brot
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Leere die Einkaufsliste nicht, lösch das Brot
< nichts geändert
= kind question
= count item 2

## asks: Milch gibt es nicht, lösch sie
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Milch gibt es nicht, lösch sie
< nichts geändert
= kind question
= count item 2

## is done: Nein, lösch die Milch
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Nein, lösch die Milch
= kind done
= item "Brot" list=Einkauf
= count item 1

## is done: Die Milch brauchen wir nicht, lösch sie
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Die Milch brauchen wir nicht, lösch sie
= kind done
= item "Brot" list=Einkauf
= count item 1

## is done: Ich kann nicht einkaufen, lösch die Milch
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Ich kann nicht einkaufen, lösch die Milch
= kind done
= item "Brot" list=Einkauf
= count item 1

# ---- "Auf welche Liste?" ----

## Nicht auf die Einkaufsliste
> Setz Käse auf die Liste
> Nicht auf die Einkaufsliste
= kind question
= count item 0
> Auf die Arbeitsliste
= item "Käse" list=Arbeit

## Einkaufsliste nicht
> Setz Käse auf die Liste
> Einkaufsliste nicht
= kind question
= count item 0
> Auf die Arbeitsliste
= item "Käse" list=Arbeit

## Nicht Einkauf
> Setz Käse auf die Liste
> Nicht Einkauf
= kind done
= count item 0

## Keine
> Setz Käse auf die Liste
> Keine
= kind done
= count item 0

## Auf keine
> Setz Käse auf die Liste
> Auf keine
= kind done
= count item 0

## Gar nicht
> Setz Käse auf die Liste
> Gar nicht
= kind done
= count item 0

## Lieber nicht
> Setz Käse auf die Liste
> Lieber nicht
= kind done
= count item 0

# ---- as it is spoken ----

## nich
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch die Milch nich
< nichts geändert
= count item 2

## net
> Setz Milch auf die Einkaufsliste
> Setz Brot auf die Einkaufsliste
> Lösch die Milch net
< nichts geändert
= count item 2

## Notiere das jetzt nicht
> Notiere das jetzt nicht
= kind done
= count note 0

## Notiere lieber nichts
> Notiere lieber nichts
= kind done
= count note 0

## Das musst du nicht notieren
> Das musst du nicht notieren
= kind done
= count note 0

## Mach daraus keine Notiz
> Mach daraus keine Notiz
= kind done
= count note 0

## Ich will keine Notiz
> Ich will keine Notiz
= kind done
= count note 0

# ---- The phone ----

## off is off
@lang en
> Turn off do not disturb
= device "on":false

## a reply
@notice "Chat" "Anna" "Hallo" reply
> Antworte Anna nicht mit bin gleich da
< nichts geändert
> Ja
= kind unhandled

## a "not" in what is written
@notice "Chat" "Anna" "Hallo" reply
> Antworte Anna mit ich komme nicht
> Ja
= replied "ich komme nicht"

# ---- The reminder offered for an alarm the clock app cannot take ----

## a yes with a "not" takes nothing
> Weck mich am 24.12. um 7
> Ja, aber nicht um 7
= count reminder 0

## not that time
> Weck mich am 24.12. um 7
> Nicht um 7
= count reminder 0
