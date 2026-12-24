# "Rückgängig" names what has no way back, as it is: an alarm that was turned off does not "stay".

## an alarm was set
> Weck mich um 7
> Rückgängig
< Das kann ich nicht zurücknehmen: der Wecker. Ich habe nichts geändert.
= alarms 1

## an alarm was turned off
@next_alarm 2026-11-11T07:00
> Schalte den Wecker aus
> Ja
= device dismiss_alarm
> Rückgängig
< Das kann ich nicht zurücknehmen: das Ausschalten des Weckers. Ich habe nichts geändert.

## the same in English
@lang en
@next_alarm 2026-11-11T07:00
> Turn off the alarm
> Yes
> Undo that
< I can't take that back: turning off the alarm. I changed nothing.

## the stopwatch was stopped
> Starte die Stoppuhr
> Stopp die Stoppuhr
> Rückgängig
< das Anhalten der Stoppuhr

## a reminder for the calendar that did not confirm it: Iris takes back her own and names the other
@setting reminder.destination calendar
@calendar unconfirmed
> Erinnere mich morgen um 8 Uhr an den Zahnarzt
< Ob es im Kalender steht, weiß ich nicht. Ich erinnere dich selbst
= reminder "Zahnarzt" 2026-11-11T08:00
> Rückgängig
< Termin
= planned 0
