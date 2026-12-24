# "Weck mich um 7, nein, lieber um 8": what is said last counts. When it is not clear what it corrects, nothing happens and
# Iris asks. Clock of every case: Tuesday 2026-11-10, 16:00, Europe/Berlin.

# ---- in the same sentence: only the corrected one is set ----

## alarm: Weck mich um 7, nein, lieber um 8
> Weck mich um 7, nein, lieber um 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich um 7 nein um 8
> Weck mich um 7 nein um 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich um 7, nein, 8
> Weck mich um 7, nein, 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich um 7, ich meine um 8
> Weck mich um 7, ich meine um 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich um 7, lieber um 8
> Weck mich um 7, lieber um 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich um 7, ach nein, um 8 Uhr
> Weck mich um 7, ach nein, um 8 Uhr
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich um 7, quatsch, um 8
> Weck mich um 7, quatsch, um 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich um 7, nein, weck mich um 8
> Weck mich um 7, nein, weck mich um 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich um 7, nein, stell ihn auf 8
> Weck mich um 7, nein, stell ihn auf 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Stell den Wecker auf 7, nein, auf 8
> Stell den Wecker auf 7, nein, auf 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich um 6, nein, um 7, nein, um 8
> Weck mich um 6, nein, um 7, nein, um 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich um 7. Nein, um 8.
> Weck mich um 7. Nein, um 8.
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich morgen um 7, nein, um 8
> Weck mich morgen um 7, nein, um 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Weck mich um 7, nein, halb 8
> Weck mich um 7, nein, halb 8
= kind done
= alarms 1
= alarm 2026-11-11T07:30

## alarm: Weck mich morgen um 7, nein, übermorgen
> Weck mich morgen um 7, nein, übermorgen
= kind question
< am Donnerstag um 7:00
= alarms 0

## alarm: Weck mich morgen um 7, nein, übermorgen um 8
> Weck mich morgen um 7, nein, übermorgen um 8
= kind question
< am Donnerstag um 8:00
= alarms 0

## alarm: the days stay
> Weck mich jeden Tag um 7, nein, um 8
= kind done
< täglich um 8:00
= alarms 1

## alarm: the days are corrected
> Weck mich jeden Tag um 7, nein, werktags
= kind done
< werktags um 7:00
= alarms 1

## timer: Stell einen Timer auf 5 Minuten, nein, auf 10 Minuten
> Stell einen Timer auf 5 Minuten, nein, auf 10 Minuten
= kind done
= count timer 1
= timer "Timer" 600s

## timer: Stell einen Timer auf 5 Minuten, nein, auf 10
> Stell einen Timer auf 5 Minuten, nein, auf 10
= kind done
= count timer 1
= timer "Timer" 600s

## timer: Stell einen Timer auf 5, nein, 10 Minuten
> Stell einen Timer auf 5, nein, 10 Minuten
= kind done
= count timer 1
= timer "Timer" 600s

## timer: Timer 5 Minuten nein 10 Minuten
> Timer 5 Minuten nein 10 Minuten
= kind done
= count timer 1
= timer "Timer" 600s

## timer: Timer 5 Minuten, nein, eine Viertelstunde
> Timer 5 Minuten, nein, eine Viertelstunde
= kind done
= count timer 1
= timer "Timer" 900s

## timer: Timer 10 Minuten, nein, 10 Sekunden
> Timer 10 Minuten, nein, 10 Sekunden
= kind done
= count timer 1
= timer "Timer" 10s

## timer: Stell einen Timer für die Nudeln auf 5 Minuten, nein, lieber auf 10 Minuten
> Stell einen Timer für die Nudeln auf 5 Minuten, nein, lieber auf 10 Minuten
= kind done
= count timer 1
= timer "Nudeln" 600s

## reminder: Erinnere mich um 18 Uhr an Oma, nein, lieber um 19 Uhr
> Erinnere mich um 18 Uhr an Oma, nein, lieber um 19 Uhr
= kind done
= count reminder 1
= reminder "Oma" 2026-11-10T19:00

## reminder: Erinnere mich in 10 Minuten an Oma, nein, in 20 Minuten
> Erinnere mich in 10 Minuten an Oma, nein, in 20 Minuten
= kind done
= count reminder 1
= reminder "Oma" 2026-11-10T16:20

## reminder: Erinnere mich in 10 Minuten an Oma, nein, in 20
> Erinnere mich in 10 Minuten an Oma, nein, in 20
= kind done
= count reminder 1
= reminder "Oma" 2026-11-10T16:20

## reminder: Erinnere mich in 10 Minuten an Oma, nein, um 18 Uhr
> Erinnere mich in 10 Minuten an Oma, nein, um 18 Uhr
= kind done
= count reminder 1
= reminder "Oma" 2026-11-10T18:00

## reminder: Erinnere mich um 18 Uhr, nein, 19 Uhr an Oma
> Erinnere mich um 18 Uhr, nein, 19 Uhr an Oma
= kind done
= count reminder 1
= reminder "Oma" 2026-11-10T19:00

## reminder: Erinnere mich morgen um 9 an Oma, nein, in 20 Minuten
> Erinnere mich morgen um 9 an Oma, nein, in 20 Minuten
= kind done
= count reminder 1
= reminder "Oma" 2026-11-10T16:20

## reminder: Erinnere mich heute um 18 Uhr an Oma, nein, morgen
> Erinnere mich heute um 18 Uhr an Oma, nein, morgen
= kind done
= count reminder 1
= reminder "Oma" 2026-11-11T18:00

## extending
> Timer 10 Minuten
> Verlängere den Timer um 5 Minuten, nein, um 10
< noch 20 Minuten

## moving
> Erinnere mich um 18 Uhr an Oma
> Verschiebe die Erinnerung an Oma auf 19 Uhr, nein, 20 Uhr
= reminder "Oma" 2026-11-10T20:00

## undo takes back the corrected one
> Erinnere mich um 18 Uhr an Oma, nein, lieber um 19 Uhr
> Rückgängig
= count reminder 0

# ---- the same in English ----

## alarm: Wake me at 7, no, at 8
@lang en
> Wake me at 7, no, at 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Wake me at 7 no 8
@lang en
> Wake me at 7 no 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Wake me at 7, I mean 8
@lang en
> Wake me at 7, I mean 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Wake me at 7, no wait, make it 8
@lang en
> Wake me at 7, no wait, make it 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Wake me at 7, actually at 8
@lang en
> Wake me at 7, actually at 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Wake me up at 7, no, wake me up at 8
@lang en
> Wake me up at 7, no, wake me up at 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Set an alarm for 7, no, for 8
@lang en
> Set an alarm for 7, no, for 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Wake me at 7, sorry, 8
@lang en
> Wake me at 7, sorry, 8
= kind done
= alarms 1
= alarm 2026-11-11T08:00

## alarm: Wake me tomorrow at 7, no, the day after tomorrow
@lang en
> Wake me tomorrow at 7, no, the day after tomorrow
= kind question
< on Thursday at 7:00
= alarms 0

## timer: Set a timer for 5 minutes, no, make that 10
@lang en
> Set a timer for 5 minutes, no, make that 10
= kind done
= count timer 1
= timer "Timer" 600s

## timer: Set a timer for 5 minutes, no, 10 minutes
@lang en
> Set a timer for 5 minutes, no, 10 minutes
= kind done
= count timer 1
= timer "Timer" 600s

## timer: Set a timer for 5, no, 10 minutes
@lang en
> Set a timer for 5, no, 10 minutes
= kind done
= count timer 1
= timer "Timer" 600s

## reminder: Remind me at 5 pm to call mom, I mean 6 pm
@lang en
> Remind me at 5 pm to call mom, I mean 6 pm
= kind done
= count reminder 1
= reminder "Call mom" 2026-11-10T18:00

## reminder: Remind me in 10 minutes to call mom, no, in 20
@lang en
> Remind me in 10 minutes to call mom, no, in 20
= kind done
= count reminder 1
= reminder "Call mom" 2026-11-10T16:20

# ---- what is not clear changes nothing and is asked about ----

## another title
> Erinnere mich um 18 Uhr an Oma, nein, an Opa
= kind question
< nichts geändert
= count reminder 0

## another name
> Stell einen Timer auf 5 Minuten für Nudeln, nein, für Reis
= kind question
= count timer 0

## later, but than what is said is not taken over
> Weck mich um 7, nein, zehn Minuten später
= kind question
= alarms 0

## two times before it
> Stell einen Timer auf 1 Stunde 30 Minuten, nein, 2
= kind question
= count timer 0

## one day for a rhythm
> Weck mich jeden Montag um 7, nein, Dienstag
= kind question
= alarms 0

## nothing behind it
> Weck mich um 7, nein
= kind question
= alarms 0

## not at all
> Erinnere mich um 7 an den Müll, nein, lieber nicht
= kind question
= count reminder 0

## another title
@lang en
> Remind me at 5 pm to call mom, no, to call dad
= kind question
< not changed anything
= count reminder 0

## the question can be answered with the whole request
> Erinnere mich um 18 Uhr an Oma, nein, an Opa
> Erinnere mich um 18 Uhr an Opa
= count reminder 1
= reminder "Opa" 2026-11-10T18:00

# ---- a "no" that corrects nothing ----

## reminder: Erinnere mich um 18 Uhr daran, Nein zu sagen
> Erinnere mich um 18 Uhr daran, Nein zu sagen
= kind done
= count reminder 1
= reminder "Nein zu sagen" 2026-11-10T18:00

## reminder: Remind me at 5 pm to say sorry
@lang en
> Remind me at 5 pm to say sorry
= kind done
= count reminder 1
= reminder "Say sorry" 2026-11-10T17:00

## reminder: Erinnere mich um 18 Uhr daran, dass ich lieber Tee trinke
> Erinnere mich um 18 Uhr daran, dass ich lieber Tee trinke
= kind done
= count reminder 1
= reminder "Lieber Tee trinke" 2026-11-10T18:00

# ---- as a sentence of its own, right after the request ----

## reminder
> Erinnere mich um 18 Uhr an Oma
> Nein, lieber um 19 Uhr
= kind done
= count reminder 1
= reminder "Oma" 2026-11-10T19:00
= planned 1

## reminder, then undo
> Erinnere mich um 18 Uhr an Oma
> Nein, lieber um 19 Uhr
> Rückgängig
= count reminder 0

## twice
> Erinnere mich um 18 Uhr an Oma
> Nein, um 19 Uhr
> Nein, doch lieber um 20 Uhr
= count reminder 1
= reminder "Oma" 2026-11-10T20:00

## timer
> Stell einen Timer auf 5 Minuten
> Nein, 10 Minuten
= count timer 1
= timer "Timer" 600s

## timer, only the number
> Stell einen Timer auf 5 Minuten
> Ich meinte 10
= count timer 1
= timer "Timer" 600s

## extended by the wrong time
> Timer 10 Minuten
> Verlängere den Timer um 5 Minuten
> Nein, um 10 Minuten
< noch 20 Minuten

## an alarm of the clock app stays, and Iris says so
> Weck mich um 7
> Nein, lieber um 8
= alarm 2026-11-11T08:00
< morgen um 8:00
< der Wecker

## the day an alarm cannot be set for stays, and the reminder is offered for the new time
> Weck mich am 24.12. um 7
= kind question
> Nein, lieber um 8
< am 24.12. um 8:00
= kind question
= alarms 0
> Ja
= count reminder 1
= reminder "Wecker" 2026-12-24T08:00

## a bare no to the offer is still a no
> Weck mich am 24.12. um 7
> Nein
= kind done
= count reminder 0

## without "nein"
> Erinnere mich um 18 Uhr an Oma
> Lieber um 19 Uhr
= count reminder 1
= reminder "Oma" 2026-11-10T19:00

## reminder
@lang en
> Remind me at 5 pm to call mom
> No, at 6 pm
= count reminder 1
= reminder "Call mom" 2026-11-10T18:00

## after a while it means nothing
> Erinnere mich um 18 Uhr an Oma
@advance 180s
> Nein, lieber um 19 Uhr
= kind unhandled
= reminder "Oma" 2026-11-10T18:00

## with nothing before it
> Nein, lieber um 19 Uhr
= kind unhandled

## a no alone takes nothing back
> Erinnere mich um 18 Uhr an Oma
> Nein
= count reminder 1

## what is not a time is no correction
> Erinnere mich um 18 Uhr an Oma
> Nein, an Opa
= kind unhandled
= reminder "Oma" 2026-11-10T18:00

## when something else came between, that is meant
> Erinnere mich um 18 Uhr an Oma
> Timer 5 Minuten
> Nein, 10 Minuten
= reminder "Oma" 2026-11-10T18:00
= count timer 1
= timer "Timer" 600s

# ---- a "no" in front of a request is no part of it ----

## timer: Nein, stell einen Timer auf 5 Minuten
> Nein, stell einen Timer auf 5 Minuten
= kind done
= count timer 1
= timer "Timer" 300s

## timer: Nee, stell einen Timer für die Nudeln auf 5 Minuten
> Nee, stell einen Timer für die Nudeln auf 5 Minuten
= kind done
= count timer 1
= timer "Nudeln" 300s

## reminder: Nein, erinnere mich um 18 Uhr an Oma
> Nein, erinnere mich um 18 Uhr an Oma
= kind done
= count reminder 1
= reminder "Oma" 2026-11-10T18:00

## timer: No, set a timer for 5 minutes
@lang en
> No, set a timer for 5 minutes
= kind done
= count timer 1
= timer "Timer" 300s

## reminder: No, remind me at 5 pm to call mom
@lang en
> No, remind me at 5 pm to call mom
= kind done
= count reminder 1
= reminder "Call mom" 2026-11-10T17:00

## no reminder is not a reminder
@lang en
> No reminder at 7
< not changed anything
= count reminder 0
= kind question

# ---- The old one stays until the new one is set ----

## Erinnere mich morgen um 9 an Oma, then: Nein, 10 Minuten
> Erinnere mich morgen um 9 an Oma
> Nein, 10 Minuten
= count reminder 1
= reminder "Oma" 2026-11-11T09:00
> Abbrechen
= count reminder 1
= reminder "Oma" 2026-11-11T09:00

## and it is taken back with "undo"
> Erinnere mich morgen um 9 an Oma
> Nein, 10 Minuten
> Rückgängig
= count reminder 0

## and it can be corrected once more
> Erinnere mich morgen um 9 an Oma
> Nein, 10 Minuten
> Nein, um 10
= count reminder 1
= reminder "Oma" 2026-11-11T10:00

## and a whole new request does not leave the question open
> Erinnere mich morgen um 9 an Oma
> Nein, 10 Minuten
> Erinnere mich morgen um 11 an Papa
= count reminder 2
= reminder "Papa" 2026-11-11T11:00

## Erinnere mich morgen um 9 an Oma, then: Nein, am 31. Februar
> Erinnere mich morgen um 9 an Oma
> Nein, am 31. Februar
= count reminder 1
= reminder "Oma" 2026-11-11T09:00

## Erinnere mich um 18 Uhr an Oma, then: Nein, nachts
> Erinnere mich um 18 Uhr an Oma
> Nein, nachts
= count reminder 1
= reminder "Oma" 2026-11-10T18:00
> Abbrechen
= count reminder 1

## Stell einen Timer auf 5 Minuten, then: Nein, abends
> Stell einen Timer auf 5 Minuten
> Nein, abends
= count timer 1
= timer "Timer" 300s
> Abbrechen
= count timer 1

## Stell einen Timer auf 5 Minuten, then: Nein, jeden Tag
> Stell einen Timer auf 5 Minuten
> Nein, jeden Tag
= count timer 1
= timer "Timer" 300s

## Remind me tomorrow at 9 to call mom, then: No, 10 minutes
@lang en
> Remind me tomorrow at 9 to call mom
> No, 10 minutes
= count reminder 1
= reminder "Call mom" 2026-11-11T09:00
> Cancel
= count reminder 1

## what the clock app has keeps its time in the answer
> Weck mich um 7
> Nein, lieber um 8
< Von vorhin bleibt aber: der Wecker um 7:00 Uhr.

# ---- A number alone is no time of day in place of a length ----

## Timer auf eine halbe Stunde, nein, auf 20
> Timer auf eine halbe Stunde, nein, auf 20
= kind question
= count timer 0

## Timer auf anderthalb Stunden, nein, auf 2
> Timer auf anderthalb Stunden, nein, auf 2
= kind question
= count timer 0

## Stell einen Timer auf eine halbe Stunde, then: Nein, auf 20
> Stell einen Timer auf eine halbe Stunde
> Nein, auf 20
= count timer 1
= timer "Timer" 1800s

## Set a timer for half an hour, no, for 20
@lang en
> Set a timer for half an hour, no, for 20
= kind question
= count timer 0

## Remind me at 6 to tell him no at 7
@lang en
> Remind me at 6 pm to tell him no at 7
= reminder "Tell him no at 7" 2026-11-10T18:00

## Stell einen Timer auf 5 Minuten, then: Nein, abends, then: Nein, 10 Minuten
> Stell einen Timer auf 5 Minuten
> Nein, abends
> Nein, 10 Minuten
= count timer 1
= timer "Timer" 600s

## Erinnere mich morgen um 9 an Oma, then twice what cannot be, and undo
> Erinnere mich heute um 20 Uhr an Papa
> Erinnere mich morgen um 9 an Oma
> Nein, am 31. Februar
> Nein, 10 Minuten
= count reminder 2
> Rückgängig
= count reminder 1
= reminder "Papa" 2026-11-10T20:00
