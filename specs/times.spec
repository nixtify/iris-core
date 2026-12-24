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
