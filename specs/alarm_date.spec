# An alarm for a certain day. Android hands the clock app no date: a single alarm rings the next time the clock shows its
# time. For any other day nothing is set, the answer says so, and a reminder is offered, which Iris plans with its date.
# Clock of every case: Tuesday 2026-11-10, 16:00, Europe/Berlin, unless it names another.

## a date weeks ahead, and the yes
> Weck mich am 24.12. um 7
< der Wecker würde morgen um 7:00 Uhr klingeln. Ich habe keinen gestellt. Soll ich dich stattdessen am 24.12. um 7:00 Uhr erinnern?
= kind question
= alarms 0
> Ja
< am 24.12. um 7:00 Uhr
= reminder "Wecker" 2026-12-24T07:00
= alarms 0

## the no
> Weck mich am 24.12. um 7
> Nein
< Abgebrochen
= alarms 0
= count reminder 0

## another request drops the offer
> Weck mich am 24.12. um 7
> Weck mich um 7
= alarm 2026-11-11T07:00
= alarms 1
= count reminder 0

## the yes can be taken back
> Weck mich am 24.12. um 7
> Ja
> Rückgängig
= count reminder 0

## the month as a word
> Stell einen Wecker für den 24. Dezember um 7 Uhr
< am 24.12. um 7:00 Uhr erinnern
= alarms 0

## a weekday
> Weck mich am Freitag um 7
< würde morgen um 7:00 Uhr klingeln
= alarms 0

## the day after tomorrow
> Weck mich übermorgen um 7
= kind question
= alarms 0

## tomorrow, when today's time is still ahead
> Weck mich morgen um 18 Uhr
< würde heute um 18:00 Uhr klingeln
= alarms 0

## the same day next week is not today
> Weck mich nächsten Dienstag um 18 Uhr
= kind question
= alarms 0

## longer than a day from now
> Weck mich in 30 Stunden
= kind question
= alarms 0

## tomorrow, and it is the next time
> Weck mich morgen um 7
= alarm 2026-11-11T07:00

## tomorrow by its date
> Weck mich am 11.11. um 7
= alarm 2026-11-11T07:00

## tomorrow by its weekday
> Weck mich am Mittwoch um 7
= alarm 2026-11-11T07:00

## today
> Weck mich heute um 18 Uhr
= alarm 2026-11-10T18:00

## to the minute a day from now
> Weck mich in 24 Stunden
= alarm 2026-11-11T16:00

## just before midnight: tomorrow is minutes away
@now 2026-11-10T23:58 Europe/Berlin
> Weck mich um 0:05
= alarm 2026-11-11T00:05

## just before midnight: tomorrow morning
@now 2026-11-10T23:58 Europe/Berlin
> Weck mich morgen um 7
= alarm 2026-11-11T07:00

## just before midnight: today is still possible
@now 2026-11-10T23:58 Europe/Berlin
> Weck mich in 10 Minuten
= alarm 2026-11-11T00:08

## just after midnight "tomorrow" is a day later than the clock app would ring, so it asks
@now 2026-11-11T00:10 Europe/Berlin
> Weck mich morgen um 7
< würde heute um 7:00 Uhr klingeln. Ich habe keinen gestellt. Soll ich dich stattdessen morgen um 7:00 Uhr erinnern?
= alarms 0

## just after midnight without a day
@now 2026-11-11T00:10 Europe/Berlin
> Weck mich um 7
= alarm 2026-11-11T07:00

## the night the clocks go back
@now 2026-10-24T22:00 Europe/Berlin
> Weck mich morgen um 7
= alarm 2026-10-25T07:00

## the night the clocks go forward
@now 2027-03-27T22:00 Europe/Berlin
> Weck mich morgen um 7
= alarm 2027-03-28T07:00

## another time zone
@now 2026-11-10T16:00 America/New_York
> Weck mich am 12.11. um 7
< morgen um 7:00 Uhr klingeln
= alarms 0

## English, and the yes
@lang en
> Wake me on December 24 at 7
< The clock app takes no date, the alarm would ring tomorrow at 7:00. I have not set one. Should I remind you
= kind question
> Yes
= reminder "Alarm" 2026-12-24T07:00
= alarms 0

## English, a weekday
@lang en
> Set an alarm for Friday at 7
= kind question
= alarms 0

## a yes: Ja, erinnere mich
> Weck mich am 24.12. um 7
> Ja, erinnere mich
= reminder "Wecker" 2026-12-24T07:00
= count reminder 1

## a yes: Ja, erinnere mich stattdessen
> Weck mich am 24.12. um 7
> Ja, erinnere mich stattdessen
= reminder "Wecker" 2026-12-24T07:00
= count reminder 1

## a yes: Ja, mach das
> Weck mich am 24.12. um 7
> Ja, mach das
= reminder "Wecker" 2026-12-24T07:00
= count reminder 1

## a yes: Gerne
> Weck mich am 24.12. um 7
> Gerne
= reminder "Wecker" 2026-12-24T07:00
= count reminder 1

## a yes: Ja, gerne
> Weck mich am 24.12. um 7
> Ja, gerne
= reminder "Wecker" 2026-12-24T07:00
= count reminder 1

## a yes: Ja, dann erinnere mich bitte
> Weck mich am 24.12. um 7
> Ja, dann erinnere mich bitte
= reminder "Wecker" 2026-12-24T07:00
= count reminder 1

## a yes: Dann erinnere mich
> Weck mich am 24.12. um 7
> Dann erinnere mich
= reminder "Wecker" 2026-12-24T07:00
= count reminder 1

## a yes: Ja, mach eine Erinnerung
> Weck mich am 24.12. um 7
> Ja, mach eine Erinnerung
= reminder "Wecker" 2026-12-24T07:00
= count reminder 1

## a yes: Ja, erinnere mich am 24.12. um 7
> Weck mich am 24.12. um 7
> Ja, erinnere mich am 24.12. um 7
= reminder "Wecker" 2026-12-24T07:00
= count reminder 1

## a yes, English: Yes, remind me
@lang en
> Wake me on December 24 at 7
> Yes, remind me
= reminder "Alarm" 2026-12-24T07:00
= count reminder 1

## a yes, English: Yes, remind me instead
@lang en
> Wake me on December 24 at 7
> Yes, remind me instead
= reminder "Alarm" 2026-12-24T07:00
= count reminder 1

## a yes, English: Yes, do that
@lang en
> Wake me on December 24 at 7
> Yes, do that
= reminder "Alarm" 2026-12-24T07:00
= count reminder 1

## a yes, English: Sure
@lang en
> Wake me on December 24 at 7
> Sure
= reminder "Alarm" 2026-12-24T07:00
= count reminder 1

## a yes, English: Yes please
@lang en
> Wake me on December 24 at 7
> Yes please
= reminder "Alarm" 2026-12-24T07:00
= count reminder 1

## a yes with another time keeps the day
> Weck mich am 24.12. um 7
> Ja, aber um 8
= reminder "Wecker" 2026-12-24T08:00

## a yes with another time keeps the day, English
@lang en
> Wake me on December 24 at 7
> Yes, but at 8
= reminder "Alarm" 2026-12-24T08:00

## a reminder about something is a new request
> Weck mich am 24.12. um 7
> Erinnere mich um 18 Uhr an Tee
= reminder "Tee" 2026-11-10T18:00
= count reminder 1

# ---- another request in the same sentence is not lost ----

## a timer
> Weck mich am Freitag um 7 und stell einen Timer auf 5 Minuten
< Ich habe keinen gestellt.
= count timer 1
= alarms 0

## a reminder
> Weck mich am 24.12. um 7 Uhr und erinnere mich um 8 an Tee
< Ich habe keinen gestellt.
= reminder "Tee" 2026-11-10T20:00
= count reminder 1
= alarms 0

## the alarm is the second one: it can still offer
> Stell einen Timer auf 5 Minuten und weck mich am Freitag um 7
< Soll ich dich stattdessen am Freitag um 7:00 Uhr erinnern?
> Ja
= count timer 1
= reminder "Wecker" 2026-11-13T07:00

## English
@lang en
> Wake me on Friday at 7 and set a timer for 5 minutes
< I have not set one.
= count timer 1
= alarms 0
