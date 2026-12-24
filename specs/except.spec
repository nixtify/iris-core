# Offline, "all but this one" changes nothing and says so. What is left out was taken as what was meant: "Stopp alle Timer
# außer Nudeln" stopped only that one, "Lösche alle Erinnerungen außer Oma" deleted Oma too after a yes.
# Clock of every case: Tuesday 2026-11-10, 16:00, Europe/Berlin.

# ---- reminders ----

## reminders: außer
> Erinnere mich um 17 Uhr an Oma
> Erinnere mich um 18 Uhr an Müll rausbringen
> Lösche alle Erinnerungen außer Oma
< nichts geändert
= kind failed
> Ja
= count reminder 2

## reminders: bis auf, without "alle"
> Erinnere mich um 17 Uhr an Oma
> Erinnere mich um 18 Uhr an Müll rausbringen
> Lösche die Erinnerungen bis auf Oma
< nichts geändert
= kind failed
= count reminder 2

## reminders: aber nicht
> Erinnere mich um 17 Uhr an Oma
> Erinnere mich um 18 Uhr an Müll rausbringen
> Lösche alle Erinnerungen, aber nicht Oma
< nichts geändert
> Ja
= count reminder 2

## reminders: behalte
> Erinnere mich um 17 Uhr an Oma
> Erinnere mich um 18 Uhr an Müll rausbringen
> Lösche alle Erinnerungen, behalte Oma
< nichts geändert
> Ja
= count reminder 2

## reminders: a title that holds such a word, said word for word
> Erinnere mich um 17 Uhr an Außer Haus essen
> Erinnere mich um 18 Uhr an Oma
> Lösche die Erinnerung Außer Haus essen
< „Außer Haus essen“ gelöscht
= reminder "Oma"
= count reminder 1

## reminders: the same title, but another one is left out
> Erinnere mich um 17 Uhr an Außer Haus essen
> Erinnere mich um 18 Uhr an Oma
> Lösche alle Erinnerungen außer Oma
< nichts geändert
> Ja
> Lösche die Erinnerung Außer Haus essen, aber nicht Oma
< nichts geändert
= count reminder 2

## reminders: "all but" is never a title
> Erinnere mich um 17 Uhr an Oma
> Erinnere mich um 18 Uhr an Außer Oma
> Lösche alle Erinnerungen außer Oma
< nichts geändert
> Ja
= count reminder 2

## reminders: as the answer to "which one"
> Erinnere mich um 17 Uhr an Oma
> Erinnere mich um 18 Uhr an Müll rausbringen
> Lösche eine Erinnerung
< Welche Erinnerung
> Alle außer Oma
< nichts geändert
> Ja
= count reminder 2

## reminders: as the answer to "really all"
> Erinnere mich um 17 Uhr an Oma
> Erinnere mich um 18 Uhr an Müll rausbringen
> Lösche alle Erinnerungen
= kind question
> Ja, außer Oma
= count reminder 2

## reminders: without an exception all of them go
> Erinnere mich um 17 Uhr an Oma
> Erinnere mich um 18 Uhr an Müll rausbringen
> Lösche alle Erinnerungen
> Ja
= count reminder 0

## en: reminders: except
@lang en
> Remind me at 5 pm to call Grandma
> Remind me at 6 pm to take out the trash
> Delete all reminders except Grandma
< not changed anything
= kind failed
> Yes
= count reminder 2

## en: reminders: but
@lang en
> Remind me at 5 pm to call Grandma
> Remind me at 6 pm to take out the trash
> Delete all reminders but Grandma
< not changed anything
> Yes
= count reminder 2

# ---- timers ----

## timers: außer
> Stell einen Nudeltimer auf 5 Minuten
> Stell einen Pizzatimer auf 9 Minuten
> Stopp alle Timer außer Nudeln
< nichts geändert
= kind failed
= count timer 2

## timers: aber nicht
> Stell einen Nudeltimer auf 5 Minuten
> Stell einen Pizzatimer auf 9 Minuten
> Beende alle Timer, aber nicht den Nudeltimer
< nichts geändert
= count timer 2

## timers: paused
> Stell einen Nudeltimer auf 5 Minuten
> Stell einen Pizzatimer auf 9 Minuten
> Pausiere alle Timer außer den Nudeltimer
< nichts geändert
= kind failed

## timers: as the answer to "which one"
> Stell einen Nudeltimer auf 5 Minuten
> Stell einen Pizzatimer auf 9 Minuten
> Stopp den Timer
= kind question
> Alle außer Nudeln
< nichts geändert
= count timer 2

## timers: the other ones
> Stell einen Nudeltimer auf 5 Minuten
> Stell einen Pizzatimer auf 9 Minuten
> Stopp alle anderen Timer
< nichts geändert
= count timer 2

## timers: both, but not one
> Stell einen Nudeltimer auf 5 Minuten
> Stell einen Pizzatimer auf 9 Minuten
> Stopp beide Timer, nur die Nudeln nicht
< nichts geändert
= count timer 2

## timers: one goes on
> Stell einen Nudeltimer auf 5 Minuten
> Stell einen Pizzatimer auf 9 Minuten
> Stopp alle Timer, Nudeln läuft weiter
< nichts geändert
= count timer 2

## timers: a sequence and a timer
> Stell einen Pizzatimer auf 9 Minuten
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
> Stopp alle Timer außer Pizza
< nichts geändert
= count timer 2

## timers: without an exception all of them end
> Stell einen Nudeltimer auf 5 Minuten
> Stell einen Pizzatimer auf 9 Minuten
> Stopp alle Timer
= count timer 0

## en: timers: except
@lang en
> Set a pasta timer for 5 minutes
> Set a pizza timer for 9 minutes
> Cancel all timers except pasta
< not changed anything
= kind failed
= count timer 2

## en: timers: the other ones
@lang en
> Set a pasta timer for 5 minutes
> Set a pizza timer for 9 minutes
> Cancel all the other timers
< not changed anything
= count timer 2

## en: timers: both, but not one
@lang en
> Set a pasta timer for 5 minutes
> Set a pizza timer for 9 minutes
> Stop both timers, keep pasta
< not changed anything
= count timer 2

## en: timers: keep
@lang en
> Set a pasta timer for 5 minutes
> Set a pizza timer for 9 minutes
> Cancel all timers, keep pasta
< not changed anything
= count timer 2

# ---- alarms ----

## alarms: außer
@next_alarm 2026-11-11T07:00
> Lösche alle Wecker außer den um 7
< nichts geändert
= kind failed

## en: alarms: except
@lang en
@next_alarm 2026-11-11T07:00
> Delete all alarms except the one at 7
< not changed anything
= kind failed

# ---- notes ----

## notes: außer
> Notiz: Reifen wechseln
> Notiz: Milch ist leer
> Lösche alle Notizen außer Reifen wechseln
< nichts geändert
= kind failed
> Ja
= count note 2

## notes: a title that holds such a word, said word for word
> Notiz: Bis auf Weiteres geschlossen
> Notiz: Milch ist leer
> Lösche die Notiz Bis auf Weiteres geschlossen
< gelöscht
= count note 1

## notes: as the answer to "which one"
> Notiz: Reifen wechseln
> Notiz: Milch ist leer
> Lösche eine Notiz
= kind question
> Alle außer Reifen
< nichts geändert
> Ja
= count note 2

## notes: without an exception all of them go
> Notiz: Reifen wechseln
> Notiz: Milch ist leer
> Lösche alle Notizen
> Ja
= count note 0

## en: notes: except
@lang en
> Note: change tires
> Note: milk is empty
> Delete all notes except change tires
< not changed anything
> Yes
= count note 2

# ---- lists ----

## lists: cleared but for one
> Setz Milch, Brot und Eier auf die Einkaufsliste
> Lösche alles außer Milch von der Einkaufsliste
< nichts geändert
= kind failed
> Ja
= count item 3

## lists: emptied but for one, without "alles"
> Setz Milch, Brot und Eier auf die Einkaufsliste
> Leere die Einkaufsliste, nur nicht die Milch
< nichts geändert
> Ja
= count item 3

## lists: taken off but for one
> Setz Milch, Brot und Eier auf die Einkaufsliste
> Streich alles bis auf Milch
< nichts geändert
= count item 3

## lists: ticked off but for one
> Setz Milch, Brot und Eier auf die Einkaufsliste
> Hake alles außer Milch ab
< nichts geändert
= count item 3

## lists: a list ticked off but for one
> Setz Milch, Brot und Eier auf die Einkaufsliste
> Hake die Einkaufsliste bis auf Milch ab
< nichts geändert
= count item 3

## lists: "ohne" alone belongs to the entry
> Setz Brot ohne Körner und Milch auf die Einkaufsliste
> Streich Brot ohne Körner von der Einkaufsliste
< Brot ohne Körner
= count item 1

## en: lists: cleared but for one
@lang en
> Put milk, bread and eggs on the shopping list
> Clear the shopping list except milk
< not changed anything
> Yes
= count item 3

## en: lists: ticked off but for one
@lang en
> Put milk, bread and eggs on the shopping list
> Check off everything but milk
< not changed anything
= count item 3
