# Sentences that used to do something else than what they say, without a word about it.

# ---- Moving a reminder keeps its time ----

## auf morgen
> Erinnere mich um 18 Uhr an Oma
> Verschieb die Erinnerung Oma auf morgen
< morgen um 18:00
= reminder "Oma" 2026-11-11T18:00

## auf Freitag
> Erinnere mich um 18 Uhr an Oma
> Verschieb die Erinnerung Oma auf Freitag
= reminder "Oma" 2026-11-13T18:00

## auf heute, where it is already
> Erinnere mich um 18 Uhr an Oma
> Verschieb die Erinnerung Oma auf heute
< Auf wann
= reminder "Oma" 2026-11-10T18:00

## auf heute, when its time is over today
> Erinnere mich morgen um 8 an Oma
> Verschieb die Erinnerung Oma auf heute
= reminder "Oma" 2026-11-11T08:00
= kind question

## to tomorrow
@lang en
> Remind me at 6 pm to call grandma
> Move the grandma reminder to tomorrow
= reminder "Call grandma" 2026-11-11T18:00

# ---- A time that only the earlier talk could tell ----

## zur gleichen Zeit sets no alarm
> Weck mich morgen zur gleichen Zeit
= kind failed

## zur selben Zeit wie heute
> Weck mich morgen zur selben Zeit wie heute
= kind failed

## same time
@lang en
> Wake me tomorrow at the same time
= kind failed

## a time beside it counts
> Weck mich um 7, gleiche Zeit wie gestern
< 7:00

## zur gleichen Zeit makes no reminder
> Erinnere mich um 18 Uhr an Oma
> Erinnere mich morgen zur gleichen Zeit an Opa
= count reminder 1

# ---- Two days ----

## tonight about something tomorrow
@lang en
> Remind me tonight about the meeting tomorrow at 9
= count reminder 0

## heute an etwas, das morgen um 9 ist
> Erinnere mich heute Abend an das Treffen morgen um 9
= count reminder 0

## the clock belongs to the first day
> Erinnere mich heute um 20 Uhr an den Test am Freitag
= reminder "Test am Freitag" 2026-11-10T20:00

# ---- Not now ----

## Lösch die Milch um 5
> Setz Milch auf die Einkaufsliste
> Lösch die Milch um 5
= item "Milch" list=Einkauf open

## Lösch die Milch morgen
> Setz Milch auf die Einkaufsliste
> Lösch die Milch morgen
= item "Milch" list=Einkauf open

## delete the milk in 5 minutes
@lang en
> Put milk on the shopping list
> Delete the milk in 5 minutes
= item "Milk" list=Shopping open

## what was done today may still be ticked off
> Setz Milch auf die Einkaufsliste
> Hak die Milch ab, die hab ich heute gekauft
= item "Milch" list=Einkauf done

## Stopp alle Timer in 5 Minuten
> Stell einen Nudeltimer auf 10 Minuten
> Stopp alle Timer in 5 Minuten
= count timer 1

## a timer of five minutes can be stopped
> Stell einen Timer auf 5 Minuten
> Stopp den 5 Minuten Timer
= count timer 0

# ---- A timer that is there ----

## Verkürz den Nudeltimer
> Stell einen Nudeltimer auf 10 Minuten
> Verkürz den Nudeltimer um 4 Minuten
< verkürzt
= timer "Nudel" 600s
= count timer 1

## Verkürz by more than is left
> Stell einen Nudeltimer auf 10 Minuten
> Verkürz den Nudeltimer um 20 Minuten
< nichts geändert
= count timer 1

## Änder den Nudeltimer
> Stell einen Nudeltimer auf 10 Minuten
> Änder den Nudeltimer auf 12 Minuten
< nichts geändert
= count timer 1

## shorten the noodle timer
@lang en
> Set a noodle timer for 10 minutes
> Shorten the noodle timer by 4 minutes
= count timer 1

# ---- All of them ----

## Verschieb alle Erinnerungen makes no new one
> Erinnere mich um 18 Uhr an Oma
> Erinnere mich morgen um 9 Uhr an Müll
> Verschieb alle Erinnerungen auf morgen
= count reminder 2
= reminder "Oma" 2026-11-10T18:00

## move all my reminders
@lang en
> Remind me at 6 pm to call grandma
> Move all my reminders to tomorrow
= count reminder 1

## change the grandma reminder
@lang en
> Remind me at 6 pm to call grandma
> Change the grandma reminder to 7 pm
= count reminder 1
= reminder "Call grandma" 2026-11-10T19:00

## a reason with a day in it does not put the request off
> Stell einen Nudeltimer auf 10 Minuten
> Stopp den Nudeltimer, ich muss morgen nicht arbeiten
= count timer 0

## Lösch die Milch, ich muss morgen früh raus
> Setz Milch auf die Einkaufsliste
> Lösch die Milch, ich muss morgen früh raus
= count item 0

## Um 5 lösch die Milch
> Setz Milch auf die Einkaufsliste
> Um 5 lösch die Milch
= item "Milch" list=Einkauf open

## Lösch den Timer morgen leaves the lists out
> Setz Milch auf die Einkaufsliste
> Stell einen Timer auf 10 Minuten
> Lösch den Timer morgen
< nicht zu einem späteren
= count timer 1

## Verkürz den Nudeltimer auf 3 Minuten
> Stell einen Nudeltimer auf 10 Minuten
> Verkürz den Nudeltimer auf 3 Minuten
< nichts geändert
= timer "Nudel" 600s
