# "Not": a sentence that says what not to do starts, makes and deletes nothing. The alarm has its cases in alarm.spec.
# Clock of every case: Tuesday 2026-11-10, 16:00, Europe/Berlin.

# ---- no timer ----

## no timer: Stell keinen Timer auf 5 Minuten
> Stell keinen Timer auf 5 Minuten
< keinen Timer gestellt
= kind done
= count timer 0

## no timer: Stell den Timer nicht auf 5 Minuten
> Stell den Timer nicht auf 5 Minuten
< keinen Timer gestellt
= kind done
= count timer 0

## no timer: Starte keinen Timer
> Starte keinen Timer
< keinen Timer gestellt
= kind done
= count timer 0

## no timer: Keinen Timer für eine halbe Stunde
> Keinen Timer für eine halbe Stunde
< keinen Timer gestellt
= kind done
= count timer 0

## no timer: Ich will keinen Timer für 5 Minuten
> Ich will keinen Timer für 5 Minuten
< keinen Timer gestellt
= kind done
= count timer 0

## no timer: Stell keinen Nudeltimer auf 5 Minuten
> Stell keinen Nudeltimer auf 5 Minuten
< keinen Timer gestellt
= kind done
= count timer 0

## no timer: Don't set a timer for 5 minutes
@lang en
> Don't set a timer for 5 minutes
< not set a timer
= kind done
= count timer 0

## no timer: Don't set a 5 minute timer
@lang en
> Don't set a 5 minute timer
< not set a timer
= kind done
= count timer 0

## no timer: Do not start a timer
@lang en
> Do not start a timer
< not set a timer
= kind done
= count timer 0

## no timer: I don't need a timer for 5 minutes
@lang en
> I don't need a timer for 5 minutes
< not set a timer
= kind done
= count timer 0

## no timer: Never set a timer for 5 minutes
@lang en
> Never set a timer for 5 minutes
< not set a timer
= kind done
= count timer 0

## goes on: Pausiere den Timer nicht
> Timer für 10 Minuten
> Pausiere den Timer nicht
< läuft weiter
= timer "Timer" 600s

## goes on: Verlängere den Timer nicht um 5 Minuten
> Timer für 10 Minuten
> Verlängere den Timer nicht um 5 Minuten
< läuft weiter
= timer "Timer" 600s

## goes on: Don't pause the timer
@lang en
> Set a timer for 10 minutes
> Don't pause the timer
< goes on
= timer "Timer" 600s

## goes on: Don't extend the timer by 5 minutes
@lang en
> Set a timer for 10 minutes
> Don't extend the timer by 5 minutes
< goes on
= timer "Timer" 600s

## not this long: Stell den Timer nicht auf 5 sondern auf 10 Minuten
> Stell den Timer nicht auf 5 sondern auf 10 Minuten
= kind question
= count timer 0
> 10 Minuten
> egal
= timer "Timer" 600s

## not this long: Stell den Timer nicht auf 5 Minuten, sondern auf 10 Minuten
> Stell den Timer nicht auf 5 Minuten, sondern auf 10 Minuten
= kind question
= count timer 0
> 10 Minuten
> egal
= timer "Timer" 600s

## not this long: Set the timer not for 5 but for 10 minutes
@lang en
> Set the timer not for 5 but for 10 minutes
= kind question
= count timer 0
> 10 minutes
> whatever
= timer "Timer" 600s

## not this long: Don't set the timer for 5 minutes but for 10 minutes
@lang en
> Don't set the timer for 5 minutes but for 10 minutes
= kind question
= count timer 0
> 10 minutes
> whatever
= timer "Timer" 600s

## still sets one: Timer für 5 Minuten damit die Eier nicht hart werden
> Timer für 5 Minuten damit die Eier nicht hart werden
= count timer 1

## still sets one: Stell einen Timer für 5 Minuten, vergiss es nicht
> Stell einen Timer für 5 Minuten, vergiss es nicht
= count timer 1

## still sets one: Set a timer for 5 minutes so the eggs don't burn
@lang en
> Set a timer for 5 minutes so the eggs don't burn
= count timer 1

## still sets one: Don't let me forget the eggs, set a timer for 5 minutes
@lang en
> Don't let me forget the eggs, set a timer for 5 minutes
= count timer 1

## still sets one: Don't forget to set a timer for 5 minutes
@lang en
> Don't forget to set a timer for 5 minutes
= count timer 1

# ---- no reminder ----

## no reminder: Erinnere mich nicht um 7 an den Müll
> Erinnere mich nicht um 7 an den Müll
< nichts geändert
= kind done
= count reminder 0

## no reminder: Erinnere mich um 7 nicht an den Müll
> Erinnere mich um 7 nicht an den Müll
< nichts geändert
= kind done
= count reminder 0

## no reminder: Erinnere mich nicht an den Müll
> Erinnere mich nicht an den Müll
< nichts geändert
= kind done
= count reminder 0

## no reminder: Erinnere mich morgen nicht an den Müll
> Erinnere mich morgen nicht an den Müll
< nichts geändert
= kind done
= count reminder 0

## no reminder: Erinnere mich nicht mehr an den Müll
> Erinnere mich nicht mehr an den Müll
< nichts geändert
= kind done
= count reminder 0

## no reminder: Erinnere mich nicht nochmal an den Müll
> Erinnere mich nicht nochmal an den Müll
< nichts geändert
= kind done
= count reminder 0

## no reminder: Erstell keine Erinnerung für morgen um 7
> Erstell keine Erinnerung für morgen um 7
< nichts geändert
= kind done
= count reminder 0

## no reminder: Keine Erinnerung an den Müll
> Keine Erinnerung an den Müll
< nichts geändert
= kind done
= count reminder 0

## no reminder: Du musst mich nicht um 7 an den Müll erinnern
> Du musst mich nicht um 7 an den Müll erinnern
< nichts geändert
= kind done
= count reminder 0

## no reminder: Du brauchst mich nicht an den Müll zu erinnern
> Du brauchst mich nicht an den Müll zu erinnern
< nichts geändert
= kind done
= count reminder 0

## no reminder: Don't remind me at 7 about the trash
@lang en
> Don't remind me at 7 about the trash
< not changed
= kind done
= count reminder 0

## no reminder: Don't remind me about the trash
@lang en
> Don't remind me about the trash
< not changed
= kind done
= count reminder 0

## no reminder: Never remind me about the trash
@lang en
> Never remind me about the trash
< not changed
= kind done
= count reminder 0

## no reminder: Don't remind me to take out the trash at 7
@lang en
> Don't remind me to take out the trash at 7
< not changed
= kind done
= count reminder 0

## no reminder: Don't create a reminder for tomorrow at 7
@lang en
> Don't create a reminder for tomorrow at 7
< not changed
= kind done
= count reminder 0

## no reminder: You don't need to remind me at 7 about the trash
@lang en
> You don't need to remind me at 7 about the trash
< not changed
= kind done
= count reminder 0

## stays: Lösch die Erinnerung Müll nicht
> Erinnere mich morgen um 9 Uhr an Müll
> Lösch die Erinnerung Müll nicht
< nichts geändert
= reminder "Müll" 2026-11-11T09:00

## stays: Lösch nicht die Erinnerung Müll
> Erinnere mich morgen um 9 Uhr an Müll
> Lösch nicht die Erinnerung Müll
< nichts geändert
= reminder "Müll" 2026-11-11T09:00

## stays: Lösch nicht alle Erinnerungen
> Erinnere mich morgen um 9 Uhr an Müll
> Lösch nicht alle Erinnerungen
< nichts geändert
= reminder "Müll" 2026-11-11T09:00

## stays: Verschieb die Erinnerung Müll nicht auf 8 Uhr
> Erinnere mich morgen um 9 Uhr an Müll
> Verschieb die Erinnerung Müll nicht auf 8 Uhr
< nichts geändert
= reminder "Müll" 2026-11-11T09:00

## stays: Don't delete the reminder Müll
@lang en
> Remind me tomorrow at 9 about Müll
> Don't delete the reminder Müll
< not changed
= reminder "Müll" 2026-11-11T09:00

## stays: Don't delete all reminders
@lang en
> Remind me tomorrow at 9 about Müll
> Don't delete all reminders
< not changed
= reminder "Müll" 2026-11-11T09:00

## stays: Don't move the reminder Müll to 8
@lang en
> Remind me tomorrow at 9 about Müll
> Don't move the reminder Müll to 8
< not changed
= reminder "Müll" 2026-11-11T09:00

## not this time: Erinnere mich nicht um 17 Uhr sondern um 18 Uhr an den Müll
> Erinnere mich nicht um 17 Uhr sondern um 18 Uhr an den Müll
< Müll
= kind question
= count reminder 0
> um 18 Uhr
= reminder "Müll" 2026-11-10T18:00

## not this time: Remind me not at 5 pm but at 6 pm about the trash
@lang en
> Remind me not at 5 pm but at 6 pm about the trash
< Trash
= kind question
= count reminder 0
> at 6 pm
= reminder "Trash" 2026-11-10T18:00

## not this time: Don't remind me at 5 pm but at 6 pm about the trash
@lang en
> Don't remind me at 5 pm but at 6 pm about the trash
< Trash
= kind question
= count reminder 0
> at 6 pm
= reminder "Trash" 2026-11-10T18:00

## the "not" is what it is about: Erinnere mich morgen um 9 daran, den Müll nicht zu vergessen
> Erinnere mich morgen um 9 daran, den Müll nicht zu vergessen
= reminder "Müll nicht zu vergessen" 2026-11-11T09:00

## the "not" is what it is about: Erinnere mich morgen um 9 nicht zu spät ins Bett zu gehen
> Erinnere mich morgen um 9 nicht zu spät ins Bett zu gehen
= reminder "Nicht zu spät ins Bett zu gehen" 2026-11-11T09:00

## the "not" is what it is about: Erinnere mich morgen um 9 daran, nicht an die Tür zu klopfen
> Erinnere mich morgen um 9 daran, nicht an die Tür zu klopfen
= reminder "Nicht an die Tür zu klopfen" 2026-11-11T09:00

## the "not" is what it is about: Remind me tomorrow at 9 not to forget the trash
@lang en
> Remind me tomorrow at 9 not to forget the trash
= reminder "Not to forget the trash" 2026-11-11T09:00

## the "not" is what it is about: Remind me tomorrow at 9 to not eat sugar
@lang en
> Remind me tomorrow at 9 to not eat sugar
= reminder "Not eat sugar" 2026-11-11T09:00

## still makes one: Vergiss nicht mich morgen um 9 an den Müll zu erinnern
> Vergiss nicht mich morgen um 9 an den Müll zu erinnern
= count reminder 1

## still makes one: Don't forget to remind me tomorrow at 9 about the trash
@lang en
> Don't forget to remind me tomorrow at 9 about the trash
= count reminder 1

## none is guessed and deleted: Erinnere mich nicht mehr an den Müll
> Erinnere mich morgen um 9 Uhr an Müll
> Erinnere mich nicht mehr an den Müll
< nichts geändert
= reminder "Müll" 2026-11-11T09:00
= count reminder 1

## the "not" is what it is about: Erinnere mich daran, Oma nicht zu vergessen
> Erinnere mich daran, Oma nicht zu vergessen
< Oma nicht zu vergessen
= kind question
> morgen um 9 Uhr
= reminder "Oma nicht zu vergessen" 2026-11-11T09:00

## not only this time
> Erinnere mich nicht nur morgen um 9 an den Müll sondern auch übermorgen
= count reminder 1

# ---- a running timer goes on ----

## goes on: Timer nicht aus
> Timer für 10 Minuten
> Timer nicht aus
< läuft weiter
= timer "Timer" 600s

## goes on: Timer nicht stoppen
> Timer für 10 Minuten
> Timer nicht stoppen
< läuft weiter
= timer "Timer" 600s

## goes on: Den Timer nicht beenden
> Timer für 10 Minuten
> Den Timer nicht beenden
< läuft weiter
= timer "Timer" 600s

## goes on: Stopp den Timer nicht sondern pausiere ihn
> Timer für 10 Minuten
> Stopp den Timer nicht sondern pausiere ihn
< läuft weiter
= timer "Timer" 600s

## goes on: Stopp nicht den Timer
> Timer für 10 Minuten
> Stopp nicht den Timer
< läuft weiter
= timer "Timer" 600s

## goes on: Bitte den Timer noch nicht beenden
> Timer für 10 Minuten
> Bitte den Timer noch nicht beenden
< läuft weiter
= timer "Timer" 600s

## goes on: Beende den Timer noch nicht
> Timer für 10 Minuten
> Beende den Timer noch nicht
< läuft weiter
= timer "Timer" 600s

## goes on: Don't stop the timer, add 5 minutes
@lang en
> Set a timer for 10 minutes
> Don't stop the timer, add 5 minutes
< goes on
= timer "Timer" 600s

## goes on: Don't end the timer yet
@lang en
> Set a timer for 10 minutes
> Don't end the timer yet
< goes on
= timer "Timer" 600s

## goes on: Timer not off
@lang en
> Set a timer for 10 minutes
> Timer not off
< goes on
= timer "Timer" 600s

## none runs: that is what it says
> Stopp den Timer nicht
< Es läuft kein Timer.
= count timer 0

## still ends: Stopp den Timer
> Timer für 10 Minuten
> Stopp den Timer
= count timer 0

# ---- the alarm stays ----

## stays: Den Wecker um 7 nicht ausschalten
@next_alarm 2026-11-11T07:00
> Den Wecker um 7 nicht ausschalten
< nichts geändert
= alarms 0
= devices 0

## stays: Wecker um 7 nicht stoppen
@next_alarm 2026-11-11T07:00
> Wecker um 7 nicht stoppen
< nichts geändert
= alarms 0
= devices 0

## stays: Lass den Wecker um 7 an
@next_alarm 2026-11-11T07:00
> Lass den Wecker um 7 an
< nichts geändert
= alarms 0
= devices 0

## stays: Leave the alarm for tomorrow on
@lang en
@next_alarm 2026-11-11T07:00
> Leave the alarm for tomorrow on
< not changed
= alarms 0
= devices 0

## stays: Keep the alarm for tomorrow
@lang en
@next_alarm 2026-11-11T07:00
> Keep the alarm for tomorrow
< not changed
= alarms 0
= devices 0

## not needed is a request to turn it off: Den Wecker um 7 brauche ich nicht
@next_alarm 2026-11-11T07:00
> Den Wecker um 7 brauche ich nicht
< 7:00
= kind question
= alarms 0

## may ask for one, and one too many is better than none: Lass den Wecker um 7 klingeln
> Lass den Wecker um 7 klingeln
= alarm 2026-11-11T07:00
