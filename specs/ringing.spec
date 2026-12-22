# What Iris says when the phone will not ring, or not on time, for a timer or a reminder: never a success that nobody hears.

## a timer the phone may not ring for is not set
@ring denied
> Timer für 10 Minuten
= kind failed
< nicht gestellt
< Benachrichtigungen
<! läuft
= card none
= count timer 0
= planned 0

## a timer the phone does not take is not set either, and no permission is blamed
@ring failed
> Nudeltimer 8 Minuten
= kind failed
< nicht gestellt
<! Benachrichtigungen
<! läuft
= card none
= count timer 0

## the same for a timer until a clock time
@ring denied
> Stelle einen Timer bis 17 Uhr
= kind failed
< nicht gestellt
= count timer 0

## a refused timer leaves nothing to undo: "undo" still means the change before it
> Erinnere mich morgen um 8 Uhr an den Zahnarzt
@ring denied
> Timer für 10 Minuten
> Mach das rückgängig
< rückgängig gemacht
= count reminder 0
= count timer 0

## a refused timer alone leaves nothing to undo at all
@ring denied
> Timer für 10 Minuten
> Mach das rückgängig
<! rückgängig gemacht

## after the permission is given the same sentence works
@ring denied
> Timer für 10 Minuten
@ring ok
> Timer für 10 Minuten
< Timer für 10 Minuten läuft.
= timer "Timer" 600s
= planned 1

## a reminder is kept although it cannot ring, and Iris says so
@ring denied
> Erinnere mich morgen um 8 Uhr an den Zahnarzt
= kind done
< gespeichert
< Zahnarzt
< morgen um 8:00
< Benachrichtigungen
<! ich erinnere dich
= reminder "Zahnarzt" 2026-11-11T08:00 open

## the phone did not take the reminder's alarm: no permission is blamed
@ring failed
> Erinnere mich morgen um 8 Uhr an den Zahnarzt
< gespeichert
<! Benachrichtigungen
<! ich erinnere dich
= reminder "Zahnarzt" 2026-11-11T08:00

## a repeating reminder that cannot ring
@ring denied
> Erinnere mich jeden Tag um 8 Uhr an die Tabletten
< gespeichert
< täglich
< Benachrichtigungen
= reminder "Tabletten" 2026-11-11T08:00 repeat=daily

## moved, but it will not ring
> Erinnere mich morgen um 8 Uhr an den Zahnarzt
@ring denied
> Verschiebe die Erinnerung Zahnarzt auf 9 Uhr
< verschoben
< Benachrichtigungen
= reminder "Zahnarzt" 2026-11-11T09:00

## snoozed, but it will not ring
> Erinnere mich in 5 Minuten an die Wäsche
@advance 5m
@fire Wäsche
@ring denied
> Erinnere mich in 10 Minuten nochmal
< Wäsche
< Benachrichtigungen
<! ich erinnere dich
= reminder "Wäsche" 2026-11-10T16:15 open

## a running timer that is changed stays, and Iris says that it will not ring
> Timer für 10 Minuten
@ring denied
> Verlängere den Timer um 5 Minuten
< noch 15 Minuten
< Benachrichtigungen
= count timer 1

## paused and going on, the phone still does not take it
> Timer für 10 Minuten
@ring failed
> Pausiere den Timer
< angehalten, noch 10 Minuten
< nicht klingeln
<! Benachrichtigungen
> Setze den Timer fort
< läuft weiter, noch 10 Minuten
< nicht klingeln
= count timer 1

## started again from the top, but it will not ring
> Timer für 10 Minuten
@advance 4m
@ring denied
> Starte den Timer neu
< neu gestartet
< Benachrichtigungen

## a timer that was paused already is not planned again, so there is nothing to report
> Timer für 10 Minuten
> Pausiere den Timer
@ring denied
> Pausiere den Timer
< schon angehalten
<! Benachrichtigungen

## undo brings a reminder back that cannot ring
> Erinnere mich morgen um 8 Uhr an den Zahnarzt
> Lösche die Erinnerung Zahnarzt
@ring denied
> Mach das rückgängig
= kind done
< rückgängig gemacht
< Benachrichtigungen
= reminder "Zahnarzt" 2026-11-11T08:00 open

## undo brings a timer back that the phone does not take
> Timer für 10 Minuten
> Beende den Timer
@ring failed
> Mach das rückgängig
< rückgängig gemacht
< nicht klingeln
<! Benachrichtigungen
= count timer 1

## undo of something that never rings says nothing about ringing
@ring denied
> Setz Milch auf die Einkaufsliste
> Mach das rückgängig
< rückgängig gemacht
<! Benachrichtigungen

## without exact alarms a timer may ring late
@ring late
> Timer für 10 Minuten
= kind done
< Timer für 10 Minuten läuft.
< etwas später
= planned 1
> Pausiere den Timer
<! etwas später
> Setze den Timer fort
< etwas später

## without exact alarms a reminder may come late
@ring late
> Erinnere mich morgen um 8 Uhr an den Zahnarzt
< Ich erinnere dich morgen um 8:00
< etwas später
> Verschiebe die Erinnerung Zahnarzt auf 9 Uhr
< verschoben
< etwas später
> Lösche die Erinnerung Zahnarzt
<! etwas später
> Mach das rückgängig
< etwas später

## everything rings: nothing is added to the sentence
> Timer für 10 Minuten
<! später
<! Benachrichtigungen
> Erinnere mich morgen um 8 Uhr an den Zahnarzt
<! später
<! Benachrichtigungen

## a repeating reminder that rang stays open when the phone refuses the next alarm
> Erinnere mich jeden Tag um 8 Uhr an die Tabletten
@now 2026-11-11T08:00
@ring denied
@fire Tabletten
= reminder "Tabletten" 2026-11-12T08:00 open

## the calendar is down: Iris names the calendar, not the task app
@setting reminder.destination calendar
@calendar down
> Erinnere mich morgen um 8 Uhr an den Zahnarzt
< Der Kalender war nicht erreichbar
< Ich erinnere dich selbst
<! Aufgaben-App
= reminder "Zahnarzt" 2026-11-11T08:00

## both: the task app took it, the calendar did not
@setting reminder.destination both
@tasklist Privat
@calendar down
> Erinnere mich morgen um 8 Uhr an den Zahnarzt
< Der Kalender war nicht erreichbar
<! Aufgaben-App

## the task app is down and Iris cannot ring either
@setting reminder.destination tasks
@tasks down
@ring denied
> Erinnere mich morgen um 8 Uhr an den Zahnarzt
< Aufgaben-App war nicht erreichbar
< gespeichert
< Benachrichtigungen
<! ich erinnere dich
= reminder "Zahnarzt" 2026-11-11T08:00

## English: a timer that cannot ring
@lang en
@ring denied
> Set a timer for 10 minutes
= kind failed
< did not set
< notifications
= count timer 0

## English: a reminder that cannot ring
@lang en
@ring denied
> Remind me tomorrow at 8 am to call the dentist
< Saved
< notifications
<! I will remind you
= count reminder 1

## English: a changed timer, and one that comes back
@lang en
> Set a timer for 10 minutes
@ring failed
> Pause the timer
< paused, 10 minutes left
< will not ring
> Cancel the timer
> Undo
< undone
< will not ring

## English: late, and the calendar
@lang en
@ring late
@setting reminder.destination calendar
@calendar down
> Remind me tomorrow at 8 am to call the dentist
< Your calendar could not be reached
< I will remind you myself
< a little late
<! task app
> Set a timer for 10 minutes
< a little late
