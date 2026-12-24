# On which days something repeats: "jeden Tag außer Sonntag" rang on Sundays too, "jeden Montag" set one alarm only. An
# exception that is not a day is not guessed: nothing is set, and the answer says so.
# Clock of every case: Tuesday 2026-11-10, 16:00, Europe/Berlin.

# ---- alarms ----

## Weck mich jeden Montag um 7
> Weck mich jeden Montag um 7
< jeden Montag um 7
= kind done

## Weck mich jeden Montag und Dienstag um 7
> Weck mich jeden Montag und Dienstag um 7
< jeden Montag und Dienstag um 7
= kind done

## the order of the days does not matter
> Weck mich jeden Sonntag und Samstag um 9
< jeden Samstag und Sonntag um 9
= kind done

## Weck mich jeden Montag, Dienstag, Mittwoch, Donnerstag und Freitag um 7
> Weck mich jeden Montag, Dienstag, Mittwoch, Donnerstag und Freitag um 7
< werktags um 7
= kind done

## Weck mich jeden Tag außer Sonntag um 7
> Weck mich jeden Tag außer Sonntag um 7
< täglich außer Sonntag um 7
= kind done

## Weck mich jeden Tag um 7 außer am Wochenende
> Weck mich jeden Tag um 7 außer am Wochenende
< werktags um 7
= kind done

## Weck mich jeden Tag um 7, aber nicht sonntags
> Weck mich jeden Tag um 7, aber nicht sonntags
< täglich außer Sonntag um 7
= kind done

## Weck mich jeden Tag um 7, sonntags nicht
> Weck mich jeden Tag um 7, sonntags nicht
< täglich außer Sonntag um 7
= kind done

## Weck mich außer sonntags jeden Tag um 7
> Weck mich außer sonntags jeden Tag um 7
< täglich außer Sonntag um 7
= kind done

## Weck mich jeden Tag um 7 außer Samstag und Sonntag
> Weck mich jeden Tag um 7 außer Samstag und Sonntag
< werktags um 7
= kind done

## Weck mich werktags um 7 außer Freitag
> Weck mich werktags um 7 außer Freitag
< jeden Montag, Dienstag, Mittwoch und Donnerstag um 7
= kind done

## Weck mich jeden Tag um 7, ich will nicht verschlafen
> Weck mich jeden Tag um 7, ich will nicht verschlafen
< steht auf täglich um 7
= kind done

## Wake me every Monday and Friday at 7
@lang en
> Wake me every Monday and Friday at 7
< every Monday and Friday at 7
= kind done

## Wake me every day except Sunday at 7
@lang en
> Wake me every day except Sunday at 7
< every day except Sunday at 7
= kind done

## Wake me every day but Sunday at 7
@lang en
> Wake me every day but Sunday at 7
< every day except Sunday at 7
= kind done

## Wake me up every day at 7 except on weekends
@lang en
> Wake me up every day at 7 except on weekends
< on weekdays at 7
= kind done

## Wake me every day at 7, not on Sundays
@lang en
> Wake me every day at 7, not on Sundays
< every day except Sunday at 7
= kind done

## Set an alarm for 7 am every day but not on Saturdays and Sundays
@lang en
> Set an alarm for 7 am every day but not on Saturdays and Sundays
< on weekdays at 7
= kind done

# ---- alarms, not understood ----

## Weck mich jeden Tag um 7 außer in den Ferien
> Weck mich jeden Tag um 7 außer in den Ferien
< nichts geändert
= kind failed

## Weck mich jeden Tag um 7 außer Sonntag und an Feiertagen
> Weck mich jeden Tag um 7 außer Sonntag und an Feiertagen
< nichts geändert
= kind failed

## Weck mich jede Woche außer Sonntag um 7
> Weck mich jede Woche außer Sonntag um 7
< nichts geändert
= kind failed

## Weck mich jeden Montag außer Montag um 7
> Weck mich jeden Montag außer Montag um 7
< nichts geändert
= kind failed

## Wake me every day at 7 except on holidays
@lang en
> Wake me every day at 7 except on holidays
< not changed anything
= kind failed

# ---- reminders ----

## Erinnere mich jeden Montag und Dienstag um 7 an den Müll
> Erinnere mich jeden Montag und Dienstag um 7 an den Müll
= reminder "Müll" 2026-11-16T07:00 repeat=days:1,2

## Erinnere mich jeden Tag außer Sonntag um 7 an die Tabletten
> Erinnere mich jeden Tag außer Sonntag um 7 an die Tabletten
= reminder "Tabletten" 2026-11-11T07:00 repeat=days:1,2,3,4,5,6

## Erinnere mich jeden Tag um 19 Uhr außer am Wochenende an Vokabeln
> Erinnere mich jeden Tag um 19 Uhr außer am Wochenende an Vokabeln
= reminder "Vokabeln" 2026-11-10T19:00 repeat=weekdays

## Erinnere mich täglich um 7 an die Tabletten außer Mittwoch
> Erinnere mich täglich um 7 an die Tabletten außer Mittwoch
= reminder "Tabletten" 2026-11-12T07:00 repeat=days:1,2,4,5,6,7

## Erinnere mich jeden Tag um 7 daran nicht zu spät ins Bett zu gehen
> Erinnere mich jeden Tag um 7 daran nicht zu spät ins Bett zu gehen
= reminder "Nicht zu spät ins Bett zu gehen" 2026-11-11T07:00 repeat=daily

## Erinnere mich morgen um 7 an alles außer Sonntag
> Erinnere mich morgen um 7 an alles außer Sonntag
= reminder "Alles außer Sonntag" 2026-11-11T07:00

## Remind me every day except Sunday at 7 am to take my pills
@lang en
> Remind me every day except Sunday at 7 am to take my pills
= reminder "Take my pills" 2026-11-11T07:00 repeat=days:1,2,3,4,5,6

## Remind me every weekday except Friday at 7 am to take my pills
@lang en
> Remind me every weekday except Friday at 7 am to take my pills
= reminder "Take my pills" 2026-11-11T07:00 repeat=days:1,2,3,4

## Remind me every day at 7 am about coffee but no sugar
@lang en
> Remind me every day at 7 am about coffee but no sugar
= reminder "Coffee but no sugar" 2026-11-11T07:00 repeat=daily

# ---- reminders, not understood ----

## Erinnere mich jeden Tag um 7 an die Tabletten außer in den Ferien
> Erinnere mich jeden Tag um 7 an die Tabletten außer in den Ferien
< nichts geändert
= count reminder 0

## Remind me every day at 7 am to take my pills except on holidays
@lang en
> Remind me every day at 7 am to take my pills except on holidays
< not changed anything
= count reminder 0
