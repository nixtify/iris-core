# Several times of day in one sentence: "jeden Tag um 7 und um 19 Uhr" is a reminder for each, "7" was the only one kept.
# Clock of every case: Tuesday 2026-11-10, 16:00, Europe/Berlin.

# ---- a reminder for each time ----

## Erinnere mich jeden Tag um 7 und um 19 Uhr an Tabletten
> Erinnere mich jeden Tag um 7 und um 19 Uhr an Tabletten
< heute um 19:00 Uhr und morgen um 7:00 Uhr
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T07:00 repeat=daily
= count reminder 2

## Erinnere mich jeden Tag um 7 und 19 Uhr an Tabletten
> Erinnere mich jeden Tag um 7 und 19 Uhr an Tabletten
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T07:00 repeat=daily
= count reminder 2

## Erinnere mich täglich um 7, 12 und 19 Uhr an Tabletten
> Erinnere mich täglich um 7, 12 und 19 Uhr an Tabletten
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T07:00 repeat=daily
= reminder "Tabletten" 2026-11-11T12:00 repeat=daily
= count reminder 3

## Erinnere mich täglich um 7 Uhr, 12 Uhr und 19 Uhr an Tabletten
> Erinnere mich täglich um 7 Uhr, 12 Uhr und 19 Uhr an Tabletten
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T07:00 repeat=daily
= reminder "Tabletten" 2026-11-11T12:00 repeat=daily
= count reminder 3

## Erinnere mich jeden Tag morgens und abends an Tabletten
> Erinnere mich jeden Tag morgens und abends an Tabletten
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T08:00 repeat=daily
= count reminder 2

## Erinnere mich jeden Morgen und Abend an Tabletten
> Erinnere mich jeden Morgen und Abend an Tabletten
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T08:00 repeat=daily
= count reminder 2

## Erinnere mich jeden Tag morgens um 7 und abends um 8 an Tabletten
> Erinnere mich jeden Tag morgens um 7 und abends um 8 an Tabletten
= reminder "Tabletten" 2026-11-10T20:00 repeat=daily
= reminder "Tabletten" 2026-11-11T07:00 repeat=daily
= count reminder 2

## Erinnere mich jeden Tag um 7 Uhr morgens und 7 Uhr abends an Tabletten
> Erinnere mich jeden Tag um 7 Uhr morgens und 7 Uhr abends an Tabletten
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T07:00 repeat=daily
= count reminder 2

## Erinnere mich jeden Tag um 7 Uhr 30 und 19 Uhr an Tabletten
> Erinnere mich jeden Tag um 7 Uhr 30 und 19 Uhr an Tabletten
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T07:30 repeat=daily
= count reminder 2

## Erinnere mich jeden Tag um 7 an Tabletten und um 19 Uhr
> Erinnere mich jeden Tag um 7 an Tabletten und um 19 Uhr
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T07:00 repeat=daily
= count reminder 2

## Erinnere mich jeden Tag um 7 und um 19 Uhr an Tabletten, außer sonntags
> Erinnere mich jeden Tag um 7 und um 19 Uhr an Tabletten, außer sonntags
= reminder "Tabletten" 2026-11-10T19:00 repeat=days:1,2,3,4,5,6
= reminder "Tabletten" 2026-11-11T07:00 repeat=days:1,2,3,4,5,6
= count reminder 2

## Erinnere mich jeden Montag um 7 und um 19 Uhr an Tabletten
> Erinnere mich jeden Montag um 7 und um 19 Uhr an Tabletten
= reminder "Tabletten" 2026-11-16T07:00 repeat=days:1
= reminder "Tabletten" 2026-11-16T19:00 repeat=days:1
= count reminder 2

## Erinnere mich morgen um 7 und um 19 Uhr an Tabletten
> Erinnere mich morgen um 7 und um 19 Uhr an Tabletten
= reminder "Tabletten" 2026-11-11T07:00
= reminder "Tabletten" 2026-11-11T19:00
= count reminder 2

## Erinnere mich um 5 und um 7 an Tabletten
> Erinnere mich um 5 und um 7 an Tabletten
= reminder "Tabletten" 2026-11-10T17:00
= reminder "Tabletten" 2026-11-10T19:00
= count reminder 2

## Remind me every day at 7 am and 7 pm to take my pills
@lang en
> Remind me every day at 7 am and 7 pm to take my pills
< today at 19:00 and tomorrow at 7:00
= reminder "Take my pills" 2026-11-10T19:00 repeat=daily
= reminder "Take my pills" 2026-11-11T07:00 repeat=daily
= count reminder 2

## Remind me every day at 7 in the morning and 7 in the evening to take my pills
@lang en
> Remind me every day at 7 in the morning and 7 in the evening to take my pills
= reminder "Take my pills" 2026-11-10T19:00 repeat=daily
= reminder "Take my pills" 2026-11-11T07:00 repeat=daily
= count reminder 2

## undo takes both back
> Erinnere mich jeden Tag um 7 und um 19 Uhr an Tabletten
> Mach das rückgängig
= count reminder 0

## the times as an answer
> Erinnere mich an Tabletten
> um 7 und um 19 Uhr
= reminder "Tabletten" 2026-11-10T19:00
= reminder "Tabletten" 2026-11-11T07:00
= count reminder 2

## the title as an answer
> Erinnere mich jeden Tag um 7 und um 19 Uhr
> Tabletten
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T07:00 repeat=daily
= count reminder 2

# ---- one time ----

## Erinnere mich um 17 Uhr an Milch und Brot
> Erinnere mich um 17 Uhr an Milch und Brot
= reminder "Milch und Brot" 2026-11-10T17:00
= count reminder 1

## Erinnere mich um 5 und 10 Eier kaufen
> Erinnere mich um 5 und 10 Eier kaufen
= reminder "10 Eier kaufen" 2026-11-10T17:00
= count reminder 1

## Erinnere mich um 17 Uhr an Seite 7 und 8
> Erinnere mich um 17 Uhr an Seite 7 und 8
= reminder "Seite 7 und 8" 2026-11-10T17:00
= count reminder 1

## Erinnere mich morgen um 7 an den Termin um 9
> Erinnere mich morgen um 7 an den Termin um 9
= reminder "Termin um 9" 2026-11-11T07:00
= count reminder 1

## Remind me tomorrow at 7 am to call Ada and Bea
@lang en
> Remind me tomorrow at 7 am to call Ada and Bea
= reminder "Call Ada and Bea" 2026-11-11T07:00
= count reminder 1

# ---- not clear, or more than one alarm: nothing is set ----

## de
> Erinnere mich jeden Tag um 7 Uhr, 12 und 19 Uhr an Tabletten
< nichts geändert
> Erinnere mich heute und morgen um 19 Uhr an Tabletten
< nichts geändert
> Erinnere mich montags um 7 und dienstags um 8 an Müll
< nichts geändert
> Weck mich um 7 und um 8
< nichts geändert
> Weck mich jeden Tag um 7 und um 8 Uhr
< nichts geändert
> Weck mich morgen und übermorgen um 7
< nichts geändert
= count reminder 0

## en
@lang en
> Remind me every day at 7 and 9 pm to take my pills
< not changed anything
> Wake me at 7 and at 8
< not changed anything
= count reminder 0

## a reminder has one time to move to
> Erinnere mich um 17 Uhr an Oma
> Verschiebe die Erinnerung Oma auf 7 und 19 Uhr
< nichts geändert
= reminder "Oma" 2026-11-10T17:00
= count reminder 1

# ---- where they go ----

## both go to the task app
@setting reminder.destination tasks
@tasklist Privat
> Erinnere mich morgen um 7 und um 19 Uhr an Tabletten
< „Tabletten“ steht morgen um 7:00 Uhr und morgen um 19:00 Uhr in deiner Aufgabenliste
= task "Tabletten" 2026-11-11T07:00
= task "Tabletten" 2026-11-11T19:00
= count reminder 0

## the task app is not there: Iris keeps both and says so once
@setting reminder.destination tasks
@tasks down
> Erinnere mich morgen um 7 und um 19 Uhr an Tabletten
< Deine Aufgaben-App war nicht erreichbar. Ich erinnere dich selbst morgen um 7:00 Uhr und morgen um 19:00 Uhr an „Tabletten“.
= count reminder 2

# ---- a time in front of a name that is a month too ----

## de: "um 8" stays a time
> Erinnere mich um 8 März anrufen
= reminder "März anrufen" 2026-11-10T20:00

## de: a date after "ab"
> Erinnere mich ab 7. Dezember um 9 an Heizung
= reminder "Heizung" 2026-12-07T09:00

## en: "at 8" stays a time
@lang en
> Remind me at 8 May call
= reminder "May call" 2026-11-10T20:00

## en: a date after "for"
@lang en
> Set a reminder for 7 December at 9 am to check the heating
= reminder "Check the heating" 2026-12-07T09:00

## an alarm with two times behind "to", en
@lang en
> Set the alarm to 6 and to 7
= alarms 0

## an alarm that moves away from two times, de
> Weck mich um 7 und um 8, nein, um 9
= alarms 0

# ---- found by the review of package 1.27: none of these may lose a time, add one or swallow a count ----

## every time of a longer list, de
> Erinnere mich jeden Tag um 7 und um 12 und um 19 Uhr an Tabletten
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T07:00 repeat=daily
= reminder "Tabletten" 2026-11-11T12:00 repeat=daily
= count reminder 3

## every time of a longer list, en
@lang en
> Remind me every day at 7 am and 1 pm and 7 pm to take my pills
= reminder "Take my pills" 2026-11-11T13:00 repeat=daily
= count reminder 3

## morning, noon and night
> Erinnere mich jeden Tag morgens, mittags und abends an Tabletten
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T08:00 repeat=daily
= reminder "Tabletten" 2026-11-11T12:00 repeat=daily
= count reminder 3

## noon said twice is one time
> Erinnere mich jeden Tag morgens um 8, mittags um 12 und abends um 8 an Tabletten
= reminder "Tabletten" 2026-11-10T20:00 repeat=daily
= reminder "Tabletten" 2026-11-11T12:00 repeat=daily
= count reminder 3

## "jeden" in front of the second part of the day
> Erinnere mich jeden Morgen und jeden Abend an Tabletten
= reminder "Tabletten" 2026-11-10T19:00 repeat=daily
= reminder "Tabletten" 2026-11-11T08:00 repeat=daily
= count reminder 2

## a number alone in front of the list, as an answer
> Erinnere mich an Tabletten
> 7 und 19 Uhr
= reminder "Tabletten" 2026-11-10T19:00
= reminder "Tabletten" 2026-11-11T07:00
= count reminder 2

## a dose is no time: behind a part of the day
> Erinnere mich jeden Tag morgens und abends 5 Tropfen zu nehmen
= reminder "5 Tropfen zu nehmen" 2026-11-10T19:00 repeat=daily
= reminder "5 Tropfen zu nehmen" 2026-11-11T08:00 repeat=daily
= count reminder 2

## a dose behind "Uhr" may be minutes: nothing is set, de
> Erinnere mich um 7 und um 19 Uhr zwei Tabletten zu nehmen
< nichts geändert
> Erinnere mich um 7 und um 19 Uhr 20 Tropfen zu nehmen
< nichts geändert
> Erinnere mich um 7 zwei Tabletten und um 19 Uhr eine
< nichts geändert
> Erinnere mich um 5 und um 10 Eier kaufen
< nichts geändert
= count reminder 0

## the evening or "pm" may be meant for both, de
> Erinnere mich jeden Abend um 7 und um 9 Uhr an Tabletten
< nichts geändert
> Erinnere mich heute Abend um 7 und um 9 an Tabletten
< nichts geändert
> Erinnere mich jeden Tag abends und um 7 an Tabletten
< nichts geändert
= count reminder 0

## the evening or "pm" may be meant for both, en
@lang en
> Remind me every day at 7 pm and at 9 to take my pills
< not changed anything
= count reminder 0

## times that belong to what it is about stay in the title, de
> Erinnere mich um 17 Uhr an Kaffee zwischen 14 und 16 Uhr
= reminder "Kaffee zwischen 14 und 16 Uhr" 2026-11-10T17:00
> Erinnere mich morgen um 8 an den Film um 18 Uhr und um 20 Uhr
= reminder "Film um 18 Uhr und um 20 Uhr" 2026-11-11T08:00
> Erinnere mich um 17 Uhr an Frühstück und Mittag
= reminder "Frühstück und Mittag" 2026-11-10T17:00
= count reminder 3

## times that belong to what it is about stay in the title, en
@lang en
> Remind me at 5 pm about the show at 7 and 8 pm
= reminder "Show at 7 and 8 pm" 2026-11-10T17:00
= count reminder 1

## another request behind the two times is done too
> Erinnere mich um 7 und um 19 Uhr an Tabletten und stell einen Timer auf 10 Minuten
= reminder "Tabletten" 2026-11-10T19:00
= reminder "Tabletten" 2026-11-11T07:00
= timer "Timer" 600s
= count reminder 2

## no hour behind "und": nothing is set
> Erinnere mich heute um 17 und um 25 Uhr an Tabletten
< nichts geändert
> Weck mich um 7 und um 25 Uhr
< nichts geändert
= count reminder 0
= alarms 0

## times side by side without "und": nothing is set
> Erinnere mich jeden Tag um 8 Uhr, 14 Uhr, 20 Uhr an Tabletten
< nichts geändert
= count reminder 0

## two alarms without "um" in front of the second
> Weck mich um 7 und 8
< nichts geändert
= alarms 0

## an offer is for one time
> Weck mich am 28.12. um 7
> Ja, um 7 und um 19 Uhr
= count reminder 0

## a date behind "gegen", de
> Erinnere mich gegen 7. Dezember an Heizung
= reminder "Heizung" 2026-12-07T09:00

## a date behind "around", en
@lang en
> Remind me around 7 December to check the heating
= reminder "Check the heating" 2026-12-07T09:00

## two times on a weekday are on the same day
> Erinnere mich am Dienstag um 7 und um 19 Uhr an Tabletten
= reminder "Tabletten" 2026-11-17T07:00
= reminder "Tabletten" 2026-11-17T19:00
= count reminder 2

## a part of the day to the question for the date would leave a time aside
> Erinnere mich an Heiligabend morgens und abends an Tabletten
> am 24.12. nur abends
< nichts geändert
= count reminder 0

## a time to the question for the title would be left aside
> Erinnere mich um 7 und um 19 Uhr
> nein, um 8
< nichts geändert
= count reminder 0

## from one alarm time to another is no list
> Stell den Wecker von 7 Uhr auf 8 Uhr
= alarm 2026-11-11T08:00

## an hour behind a later time may be the afternoon one, de
> Erinnere mich mittags und um 6 an Tabletten
< nichts geändert
> Erinnere mich um 18:30 und halb acht an Tabletten
< nichts geändert
> Erinnere mich um 19 Uhr und um 7 an Tabletten
< nichts geändert
= count reminder 0

## an hour behind a later time may be the afternoon one, en
@lang en
> Remind me at noon and at 6 to take my pills
< not changed anything
> Remind me at noon and one to take my pills
< not changed anything
= count reminder 0

## an hour in front of noon is in the morning
> Erinnere mich um 8 und mittags an Tabletten
= reminder "Tabletten" 2026-11-11T08:00
= reminder "Tabletten" 2026-11-11T12:00
= count reminder 2

## midnight says nothing about the half of the day of the other time
> Erinnere mich um Mitternacht und um 8 an Tabletten
= reminder "Tabletten" 2026-11-10T20:00
= reminder "Tabletten" 2026-11-11T00:00
= count reminder 2
