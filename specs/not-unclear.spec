# "Not" that no pattern explains: Iris neither guesses nor acts, she asks what is meant. What is clear is in not.spec.
# Clock of every case: Tuesday 2026-11-10, 16:00, Europe/Berlin.

# ---- a running timer goes on ----

## asks: Mach den Timer jetzt nicht aus
> Timer für 10 Minuten
> Mach den Timer jetzt nicht aus
< nichts geändert
= kind question
= timer "Timer" 600s

## asks: Du sollst den Timer nicht stoppen
> Timer für 10 Minuten
> Du sollst den Timer nicht stoppen
< nichts geändert
= kind question
= timer "Timer" 600s

## asks: Ich will den Timer nicht stoppen
> Timer für 10 Minuten
> Ich will den Timer nicht stoppen
< nichts geändert
= kind question
= timer "Timer" 600s

## asks: Stopp keinen Timer
> Timer für 10 Minuten
> Stopp keinen Timer
< nichts geändert
= kind question
= timer "Timer" 600s

## asks: Beende keinen Timer
> Timer für 10 Minuten
> Beende keinen Timer
< nichts geändert
= kind question
= timer "Timer" 600s

## asks: Stopp auf keinen Fall den Timer
> Timer für 10 Minuten
> Stopp auf keinen Fall den Timer
< nichts geändert
= kind question
= timer "Timer" 600s

## asks: Verlängere den Timer bloß nicht um 5 Minuten
> Timer für 10 Minuten
> Verlängere den Timer bloß nicht um 5 Minuten
< nichts geändert
= kind question
= timer "Timer" 600s

## asks: You must not stop the timer
@lang en
> Set a timer for 10 minutes
> You must not stop the timer
< not changed anything
= kind question
= timer "Timer" 600s

## asks: I don't want to stop the timer
@lang en
> Set a timer for 10 minutes
> I don't want to stop the timer
< not changed anything
= kind question
= timer "Timer" 600s

## asks: Stop no timer
@lang en
> Set a timer for 10 minutes
> Stop no timer
< not changed anything
= kind question
= timer "Timer" 600s

## asks: You shouldn't cancel the timer
@lang en
> Set a timer for 10 minutes
> You shouldn't cancel the timer
< not changed anything
= kind question
= timer "Timer" 600s

## of two timers the one that is ruled out goes on
> Nudeltimer für 10 Minuten
> Eiertimer für 5 Minuten
> Stopp den Timer
= kind question
> Nicht den Nudeltimer
< nichts geändert
= count timer 2

## asks: Stopp den Timer noch nicht, ich brauche ihn noch
> Timer für 10 Minuten
> Stopp den Timer noch nicht, ich brauche ihn noch
< nichts geändert
= kind question
= timer "Timer" 600s

## asks: Kannst du den Timer bitte nicht stoppen
> Timer für 10 Minuten
> Kannst du den Timer bitte nicht stoppen
< nichts geändert
= kind question
= timer "Timer" 600s

## asks: Kannst du nicht den Timer stoppen
> Timer für 10 Minuten
> Kannst du nicht den Timer stoppen
< nichts geändert
= kind question
= timer "Timer" 600s

## of two timers the one that is ruled out is not paused either
> Nudeltimer für 10 Minuten
> Eiertimer für 5 Minuten
> Pausiere den Timer
= kind question
> Nicht Nudel
< nichts geändert

## still ends: Stopp den Timer, ich brauche ihn nicht mehr
> Timer für 10 Minuten
> Stopp den Timer, ich brauche ihn nicht mehr
= kind done
= count timer 0

## still ends: Ich brauche ihn nicht mehr, stopp den Timer
> Timer für 10 Minuten
> Ich brauche ihn nicht mehr, stopp den Timer
= kind done
= count timer 0

## still ends: Stop the timer, I don't need it anymore
@lang en
> Set a timer for 10 minutes
> Stop the timer, I don't need it anymore
= kind done
= count timer 0

# ---- no timer is started ----

## nothing: Nein, keinen Timer auf 5 Minuten
> Nein, keinen Timer auf 5 Minuten
< keinen Timer gestellt
= kind done
= count timer 0

## asks: Stell auf keinen Fall einen Timer für 5 Minuten
> Stell auf keinen Fall einen Timer für 5 Minuten
< nichts geändert
= kind question
= count timer 0

## asks: Stell nie wieder einen Timer für 5 Minuten
> Stell nie wieder einen Timer für 5 Minuten
< nichts geändert
= kind question
= count timer 0

## asks: Ich will nicht, dass du einen Timer für 5 Minuten stellst
> Ich will nicht, dass du einen Timer für 5 Minuten stellst
< nichts geändert
= kind question
= count timer 0

## asks: Stell den Timer jetzt nicht auf 5 Minuten
> Stell den Timer jetzt nicht auf 5 Minuten
< nichts geändert
= kind question
= count timer 0

## asks: Den Timer auf 5 Minuten nicht starten
> Den Timer auf 5 Minuten nicht starten
< nichts geändert
= kind question
= count timer 0

## asks: Ich brauche keinen Timer mehr
> Ich brauche keinen Timer mehr
< nichts geändert
= kind question
= count timer 0

## asks: You don't need to set a timer for 5 minutes
@lang en
> You don't need to set a timer for 5 minutes
< not changed anything
= kind question
= count timer 0

## asks: Not a timer for 5 minutes
@lang en
> Not a timer for 5 minutes
< not changed anything
= kind question
= count timer 0

## asks: Don't you set a timer for 5 minutes
@lang en
> Don't you set a timer for 5 minutes
< not changed anything
= kind question
= count timer 0

## asks: I said no timer for 5 minutes
@lang en
> I said no timer for 5 minutes
< not changed anything
= kind question
= count timer 0

## asks: Ein Timer auf 5 Minuten ist nicht nötig
> Ein Timer auf 5 Minuten ist nicht nötig
< nichts geändert
= kind question
= count timer 0

## asks: A timer for 5 minutes is not needed
@lang en
> A timer for 5 minutes is not needed
< not changed anything
= kind question
= count timer 0

## asks: Stell keinen Timer auf 10 Minuten für die Nudeln
> Stell keinen Timer auf 10 Minuten für die Nudeln
< nichts geändert
= kind question
= count timer 0

## asks: Stell den Timer auf 10, nicht auf 5 Minuten
> Stell den Timer auf 10, nicht auf 5 Minuten
< nichts geändert
= kind question
= count timer 0

## asks: Timer auf 5 Minuten bitte lieber doch nicht
> Timer auf 5 Minuten bitte lieber doch nicht
< nichts geändert
= kind question
= count timer 0

## asks: Don't set a timer for 10 minutes for the pasta
@lang en
> Don't set a timer for 10 minutes for the pasta
< not changed anything
= kind question
= count timer 0

## asks: Set the timer for 10, not for 5 minutes
@lang en
> Set the timer for 10, not for 5 minutes
< not changed anything
= kind question
= count timer 0

## still sets one: Stell einen Timer auf 5 Minuten, nicht vergessen
> Stell einen Timer auf 5 Minuten, nicht vergessen
= kind done
= count timer 1

## still sets one: Stell einen Timer für nicht mehr als 5 Minuten
> Stell einen Timer für nicht mehr als 5 Minuten
= kind done
= count timer 1

## still sets one: Kannst du nicht einen Timer auf 5 Minuten stellen
> Kannst du nicht einen Timer auf 5 Minuten stellen
= kind done
= count timer 1

## still sets one: Vergiss nicht, einen Timer auf 5 Minuten zu stellen
> Vergiss nicht, einen Timer auf 5 Minuten zu stellen
= kind done
= count timer 1

## still sets one: Timer 5 Minuten für Nudeln nicht verkochen
> Timer 5 Minuten für Nudeln nicht verkochen
= kind done
= count timer 1

## still sets one: Ich will das nicht vergessen, stell einen Timer auf 5 Minuten
> Ich will das nicht vergessen, stell einen Timer auf 5 Minuten
= kind done
= count timer 1

## still sets one: Don't forget to set a timer for 5 minutes
@lang en
> Don't forget to set a timer for 5 minutes
= kind done
= count timer 1

## still sets one: Can't you set a timer for 5 minutes
@lang en
> Can't you set a timer for 5 minutes
= kind done
= count timer 1

## still sets one: Set a timer for no more than 5 minutes
@lang en
> Set a timer for no more than 5 minutes
= kind done
= count timer 1

## still sets one: No, set a timer for 5 minutes
@lang en
> No, set a timer for 5 minutes
= kind done
= count timer 1

# ---- no reminder is made and none deleted ----

## asks: Ich möchte nicht um 7 an den Müll erinnert werden
> Erinnere mich morgen um 9 an Müll
> Ich möchte nicht um 7 an den Müll erinnert werden
< nichts geändert
= kind question
= count reminder 1

## asks: Sag mir nicht um 7 Bescheid
> Erinnere mich morgen um 9 an Müll
> Sag mir nicht um 7 Bescheid
< nichts geändert
= kind question
= count reminder 1

## asks: Sag mir um 7 nicht Bescheid
> Erinnere mich morgen um 9 an Müll
> Sag mir um 7 nicht Bescheid
< nichts geändert
= kind question
= count reminder 1

## asks: Erinnere mich an den Müll nicht um 7
> Erinnere mich morgen um 9 an Müll
> Erinnere mich an den Müll nicht um 7
< nichts geändert
= kind question
= count reminder 1

## asks: Ich will nicht, dass du mich um 7 an den Müll erinnerst
> Erinnere mich morgen um 9 an Müll
> Ich will nicht, dass du mich um 7 an den Müll erinnerst
< nichts geändert
= kind question
= count reminder 1

## asks: Mach für morgen um 9 auf keinen Fall eine Erinnerung an Müll
> Erinnere mich morgen um 9 an Müll
> Mach für morgen um 9 auf keinen Fall eine Erinnerung an Müll
< nichts geändert
= kind question
= count reminder 1

## asks: Lösche auf keinen Fall die Erinnerung an Müll
> Erinnere mich morgen um 9 an Müll
> Lösche auf keinen Fall die Erinnerung an Müll
< nichts geändert
= kind question
= count reminder 1

## asks: No reminder at 7
@lang en
> Remind me tomorrow at 9 about trash
> No reminder at 7
< not changed anything
= kind question
= count reminder 1

## asks: Remind me not at 7 about trash
@lang en
> Remind me tomorrow at 9 about trash
> Remind me not at 7 about trash
< not changed anything
= kind question
= count reminder 1

## asks: Don't let me know at 7
@lang en
> Remind me tomorrow at 9 about trash
> Don't let me know at 7
< not changed anything
= kind question
= count reminder 1

## asks: I'd rather not have a reminder at 7
@lang en
> Remind me tomorrow at 9 about trash
> I'd rather not have a reminder at 7
< not changed anything
= kind question
= count reminder 1

## asks: I don't want to delete the reminder about trash
@lang en
> Remind me tomorrow at 9 about trash
> I don't want to delete the reminder about trash
< not changed anything
= kind question
= count reminder 1

## asks: Eine Erinnerung um 7 ist nicht nötig
> Eine Erinnerung um 7 ist nicht nötig
< nichts geändert
= kind question
= count reminder 0

## asks: Warum hast du mich nicht um 7 an den Müll erinnert
> Warum hast du mich nicht um 7 an den Müll erinnert
< nichts geändert
= kind question
= count reminder 0

## asks: Erinnere mich an den Müll nicht schon um 7
> Erinnere mich an den Müll nicht schon um 7
< nichts geändert
= kind question
= count reminder 0

## asks: Erinnere mich um 7 an den Müll, nein, lieber nicht
> Erinnere mich um 7 an den Müll, nein, lieber nicht
< nichts geändert
= kind question
= count reminder 0

## still makes one: Erinnere mich um 7 daran, den Müll nicht zu vergessen
> Erinnere mich um 7 daran, den Müll nicht zu vergessen
= kind done
= count reminder 1

## still makes one: Erinnere mich um 20 Uhr, dass ich nicht rauchen soll
> Erinnere mich um 20 Uhr, dass ich nicht rauchen soll
= kind done
= count reminder 1

## still makes one: Erinnere mich um 18 Uhr daran, keinen Kaffee mehr zu trinken
> Erinnere mich um 18 Uhr daran, keinen Kaffee mehr zu trinken
= kind done
= count reminder 1

## still makes one: Kannst du mich nicht um 7 an den Müll erinnern
> Kannst du mich nicht um 7 an den Müll erinnern
= kind done
= count reminder 1

## still makes one: Erinnere mich daran, dass ich nicht um 7 komme
> Erinnere mich daran, dass ich nicht um 7 komme
= kind done
= count reminder 1

## still makes one: Ich will nicht zu spät kommen, erinnere mich um 7 an den Bus
> Ich will nicht zu spät kommen, erinnere mich um 7 an den Bus
= kind done
= count reminder 1

## still makes one: Vergiss nicht, morgen um 9 an Oma zu denken
> Vergiss nicht, morgen um 9 an Oma zu denken
= kind done
= count reminder 1

## still makes one: Remind me tomorrow at 9 not to be late
@lang en
> Remind me tomorrow at 9 not to be late
= kind done
= count reminder 1

## still makes one: Remind me in 10 minutes to not leave the oven on
@lang en
> Remind me in 10 minutes to not leave the oven on
= kind done
= count reminder 1

## still makes one: Remind me at 8 that there is no school
@lang en
> Remind me at 8 that there is no school
= kind done
= count reminder 1

## still makes one: Why don't you remind me at 7 about trash
@lang en
> Why don't you remind me at 7 about trash
= kind done
= count reminder 1

## not this day: the day is asked for, and what it is about stays
> Erinnere mich nicht heute, sondern morgen um 9 an Müll
= kind question
= count reminder 0
> Morgen um 9
= reminder "Müll" 2026-11-11T09:00

## not this day, in English
@lang en
> Remind me not today but tomorrow at 9 about trash
= kind question
= count reminder 0
> Tomorrow at 9
= reminder "Trash" 2026-11-11T09:00

## the reminder that is ruled out is not deleted unasked
> Erinnere mich morgen um 9 an Müll
> Erinnere mich morgen um 10 an Milch
> Lösche die Erinnerung
= kind question
> Nicht Müll
= kind question
= count reminder 2

## a "not" in the name of a reminder is its name
> Erinnere mich morgen um 9 daran, nicht zu rauchen
> Erinnere mich morgen um 10 an Milch
> Lösche die Erinnerung
= kind question
> Nicht zu rauchen
= kind done
= reminder "Milch"
= count reminder 1

## not again later: Du sollst mich nicht später nochmal erinnern
> Erinnere mich morgen um 9 an Müll
> Du sollst mich später nicht nochmal an Müll erinnern
= count reminder 1
= reminder "Müll" 2026-11-11T09:00

## not again: Erinnere mich bloß nicht nochmal in 10 Minuten
> Erinnere mich morgen um 9 an Müll
> Bloß nicht nochmal erinnern in 10 Minuten
< nichts geändert
= kind question
= count reminder 1

## goes on: Verschieb die Erinnerung an Müll
> Erinnere mich morgen um 9 an Müll
> Verschieb auf keinen Fall die Erinnerung an Müll auf 10 Uhr
< nichts geändert
= reminder "Müll" 2026-11-11T09:00

# ---- no alarm is set and none turned off ----

## stays: Der Wecker um 7 soll an bleiben
@next_alarm 2026-11-11T07:00
> Der Wecker um 7 soll an bleiben
< nichts geändert
= alarms 0
= devices 0

## stays: Der Wecker um 7 bleibt an
@next_alarm 2026-11-11T07:00
> Der Wecker um 7 bleibt an
< nichts geändert
= alarms 0
= devices 0

## stays: Lass den Wecker um 7 bitte an sein
@next_alarm 2026-11-11T07:00
> Lass den Wecker um 7 bitte an sein
< nichts geändert
= alarms 0
= devices 0

## stays: The alarm at 7 should stay on
@lang en
@next_alarm 2026-11-11T07:00
> The alarm at 7 should stay on
< not changed
= alarms 0
= devices 0

## stays: I want the alarm at 7 to stay on
@lang en
@next_alarm 2026-11-11T07:00
> I want the alarm at 7 to stay on
< not changed
= alarms 0
= devices 0

## asks: Stell auf keinen Fall einen Wecker auf 7
@next_alarm 2026-11-11T07:00
> Stell auf keinen Fall einen Wecker auf 7
< nichts geändert
= kind question
= alarms 0
= devices 0

## asks: Ich will nicht, dass du einen Wecker auf 7 stellst
@next_alarm 2026-11-11T07:00
> Ich will nicht, dass du einen Wecker auf 7 stellst
< nichts geändert
= kind question
= alarms 0
= devices 0

## asks: Du sollst mich nicht um 7 wecken, stell keinen Wecker auf 7
@next_alarm 2026-11-11T07:00
> Du sollst mich nicht um 7 wecken, stell keinen Wecker auf 7
< nichts geändert
= kind question
= alarms 0
= devices 0

## asks: Weck mich morgen nicht schon um 7
@next_alarm 2026-11-11T07:00
> Weck mich morgen nicht schon um 7
< nichts geändert
= kind question
= alarms 0
= devices 0

## asks: You must not set an alarm for 7
@lang en
@next_alarm 2026-11-11T07:00
> You must not set an alarm for 7
< not changed anything
= kind question
= alarms 0
= devices 0

## asks: There should be no alarm at 7
@lang en
@next_alarm 2026-11-11T07:00
> There should be no alarm at 7
< not changed anything
= kind question
= alarms 0
= devices 0

## asks: Not an alarm for 7
@lang en
@next_alarm 2026-11-11T07:00
> Not an alarm for 7
< not changed anything
= kind question
= alarms 0
= devices 0

## asks: An alarm for 7 is not necessary
@lang en
> An alarm for 7 is not necessary
< not changed anything
= kind question
= alarms 0

## asks: Lösch den nächsten Wecker bloß nicht
@next_alarm 2026-11-11T07:00
> Lösch den nächsten Wecker bloß nicht
< nichts geändert
= kind question
= devices 0

## still sets one: Weck mich um 7 und nicht später
> Weck mich um 7 und nicht später
= alarm 2026-11-11T07:00

## still sets one: Stell den Wecker auf 7, nicht auf 8
> Stell den Wecker auf 7, nicht auf 8
= alarm 2026-11-11T07:00

## still sets one: Ich will morgen nicht verschlafen, weck mich um 7
> Ich will morgen nicht verschlafen, weck mich um 7
= alarm 2026-11-11T07:00

## still sets one: Wake me at 7 not at 8
@lang en
> Wake me at 7 not at 8
= alarm 2026-11-11T07:00

## still sets one: Damit ich nicht zu spät komme, weck mich um 7
> Damit ich nicht zu spät komme, weck mich um 7
= alarm 2026-11-11T07:00

## still sets one: Set an alarm for 7 so I don't oversleep
@lang en
> Set an alarm for 7 so I don't oversleep
= alarm 2026-11-11T07:00

# ---- the "not" is about something else than the request ----

## is done: Die Nudeln sind noch nicht fertig, verlängere den Timer um 5 Minuten
> Timer für 10 Minuten
> Die Nudeln sind noch nicht fertig, verlängere den Timer um 5 Minuten
= kind done
< noch 15 Minuten

## is done: Verlängere den Timer um 5 Minuten, die Nudeln sind noch nicht fertig
> Timer für 10 Minuten
> Verlängere den Timer um 5 Minuten, die Nudeln sind noch nicht fertig
= kind done
< noch 15 Minuten

## is done: Ich kann gerade nicht, pausiere den Timer
> Timer für 10 Minuten
> Ich kann gerade nicht, pausiere den Timer
= kind done
< angehalten

## is done: Den Timer brauche ich nicht mehr, mach ihn aus
> Timer für 10 Minuten
> Den Timer brauche ich nicht mehr, mach ihn aus
= kind done
= count timer 0

## is done: The pasta isn't done, extend the timer by 5 minutes
@lang en
> Set a timer for 10 minutes
> The pasta isn't done, extend the timer by 5 minutes
= kind done
< 15 minutes left

## is done: I can't right now, pause the timer
@lang en
> Set a timer for 10 minutes
> I can't right now, pause the timer
= kind done
< paused

## is done: I don't need the timer anymore, stop the timer
@lang en
> Set a timer for 10 minutes
> I don't need the timer anymore, stop the timer
= kind done
= count timer 0

## is done: Ich schaffe es nicht, verschiebe die Erinnerung Oma auf 20 Uhr
> Erinnere mich um 18 Uhr an Oma
> Ich schaffe es nicht, verschiebe die Erinnerung Oma auf 20 Uhr
= kind done
= reminder "Oma" 2026-11-10T20:00

## is done: I can't make it, move the reminder Grandma to 8 pm
@lang en
> Remind me at 6 pm about Grandma
> I can't make it, move the reminder Grandma to 8 pm
= kind done
= reminder "Grandma" 2026-11-10T20:00

## asks which one it turns off: Lösche den Wecker, ich muss morgen nicht arbeiten
@next_alarm 2026-11-11T07:00
> Lösche den Wecker, ich muss morgen nicht arbeiten
< den nächsten Wecker morgen um 7:00 Uhr ausschalten
= kind question
= devices 0

## asks: Stopp den Timer noch nicht, die Nudeln sind noch nicht fertig
> Timer für 10 Minuten
> Stopp den Timer noch nicht, die Nudeln sind noch nicht fertig
< nichts geändert
= kind question
= timer "Timer" 600s

## asks: Verlängere den Timer nicht, die Nudeln sind fertig
> Timer für 10 Minuten
> Verlängere den Timer nicht, die Nudeln sind fertig
< nichts geändert
= kind question
= timer "Timer" 600s

## starts none: Einen Timer auf 5 Minuten brauche ich nicht mehr
> Einen Timer auf 5 Minuten brauche ich nicht mehr
< nichts geändert
= kind question
= count timer 0

## asks: Ein Timer auf 5 Minuten muss nicht sein
> Ein Timer auf 5 Minuten muss nicht sein
< nichts geändert
= kind question
= count timer 0
= alarms 0

## asks: Niemand braucht einen Timer auf 5 Minuten
> Niemand braucht einen Timer auf 5 Minuten
< nichts geändert
= kind question
= count timer 0
= alarms 0

## asks: Stell weder Timer noch Wecker auf 7 Uhr
> Stell weder Timer noch Wecker auf 7 Uhr
< nichts geändert
= kind question
= count timer 0
= alarms 0

## asks: Nobody needs a timer for 5 minutes
@lang en
> Nobody needs a timer for 5 minutes
< not changed anything
= kind question
= count timer 0
= alarms 0

## asks: Set neither a timer nor an alarm for 7
@lang en
> Set neither a timer nor an alarm for 7
< not changed anything
= kind question
= count timer 0
= alarms 0

## is done: Extend the timer by 5 minutes, the pasta isn't done yet
@lang en
> Set a timer for 10 minutes
> Extend the timer by 5 minutes, the pasta isn't done yet
= kind done
< 15 minutes left

## asks with the real name, as without the reason: Lösche die Erinnerung an Oma, die brauche ich nicht mehr
> Erinnere mich um 18 Uhr an Oma
> Lösche die Erinnerung an Oma, die brauche ich nicht mehr
< Soll ich „Oma“ löschen?
= count reminder 1

## asks with the real name, as without the reason: Lösche die Erinnerung an Oma, das ist nicht mehr nötig
> Erinnere mich um 18 Uhr an Oma
> Lösche die Erinnerung an Oma, das ist nicht mehr nötig
< Soll ich „Oma“ löschen?
= count reminder 1

# ---- a "nein" at the end takes the request back ----

## asks: Lösche alle Timer, nein
> Timer 10 Minuten Eier
> Timer 12 Minuten Reis
> Lösche alle Timer, nein
< nichts geändert
= kind question
= count timer 2

## asks: Stopp den Timer, nee
> Timer 10 Minuten Eier
> Stopp den Timer, nee
< nichts geändert
= kind question
= count timer 1

## asks: Timer 5 Minuten? Nein
> Timer 5 Minuten? Nein
< nichts geändert
= kind question
= count timer 0

## asks: Stell einen Timer auf 5 Minuten, nö
> Stell einen Timer auf 5 Minuten, nö
< nichts geändert
= kind question
= count timer 0

## asks: Weck mich um 7, nein
> Weck mich um 7, nein
< nichts geändert
= kind question
= alarms 0

## asks: Erinnere mich um 18 Uhr an Oma, nein
> Erinnere mich um 18 Uhr an Oma, nein
< nichts geändert
= kind question
= count reminder 0

## asks: Lösche die Erinnerung an Oma, nein
> Erinnere mich um 18 Uhr an Oma
> Lösche die Erinnerung an Oma, nein
< nichts geändert
= kind question
= count reminder 1

## asks: Cancel all timers, no
@lang en
> Set a timer for 10 minutes for eggs
> Cancel all timers, no
< not changed anything
= kind question
= count timer 1

# ---- and one at the start does not ----

## still sets one: Nein, stell einen Timer auf 5 Minuten
> Nein, stell einen Timer auf 5 Minuten
= kind done
= count timer 1

## still sets one: Nee, weck mich um 8
> Nee, weck mich um 8
= alarm 2026-11-11T08:00

## is done: Nein, lösche den Timer
> Timer 10 Minuten Eier
> Nein, lösche den Timer
= count timer 0

# ---- a verb behind "nicht" ----

## asks: Du brauchst ihn nicht stoppen, den Timer
> Timer 10 Minuten Eier
> Du brauchst ihn nicht stoppen, den Timer
= kind question
= count timer 1

## is done: Ich brauche ihn nicht, lösche den Timer
> Timer 10 Minuten Eier
> Ich brauche ihn nicht, lösche den Timer
= count timer 0

## is done: Ich brauche ihn nicht mehr, lösche den Timer
> Timer 10 Minuten Eier
> Ich brauche ihn nicht mehr, lösche den Timer
= count timer 0

## is done: Lösche den Timer, ich brauche ihn nicht
> Timer 10 Minuten Eier
> Lösche den Timer, ich brauche ihn nicht
= count timer 0

# ---- a "not" that leaves a day out is understood, another one beside it is not ----

## is done: Weck mich jeden Tag um 7, sonntags nicht
> Weck mich jeden Tag um 7, sonntags nicht
= kind done
= alarms 1

## asks: Weck mich auf keinen Fall jeden Tag um 7, sonntags nicht
> Weck mich auf keinen Fall jeden Tag um 7, sonntags nicht
= kind question
= alarms 0

# ---- the answer to the question ----

## nothing: that is all
> Timer für 10 Minuten
> Stopp keinen Timer
= kind question
> Nichts
< abgebrochen
= timer "Timer" 600s

## better not: that is all, too
> Timer für 10 Minuten
> Stopp keinen Timer
= kind question
> Lieber nicht
< abgebrochen
= timer "Timer" 600s

## a new request is carried out
> Timer für 10 Minuten
> Stopp keinen Timer
= kind question
> Stopp den Timer
= count timer 0

## nothing, in English
@lang en
> Not a timer for 5 minutes
= kind question
> No
< cancelled
= count timer 0
