# Days left out in other words than "außer" and "sonntags nicht". "Weck mich um 7, sonntags nicht mehr" set an alarm for every
# Sunday, "Sonntag ausgenommen" one for the next Sunday. Where nothing repeats there is nothing a day can be left out of:
# nothing is set, and the answer says what to say instead.
# Clock of every case: Tuesday 2026-11-10, 16:00, Europe/Berlin.

# ---- something repeats ----

## Weck mich jeden Tag um 7, sonntags nicht mehr
> Weck mich jeden Tag um 7, sonntags nicht mehr
< täglich außer Sonntag um 7
= kind done

## Weck mich jeden Tag um 7, am Sonntag nicht mehr
> Weck mich jeden Tag um 7, am Sonntag nicht mehr
< täglich außer Sonntag um 7
= kind done

## Weck mich jeden Tag um 7, aber sonntags nicht mehr
> Weck mich jeden Tag um 7, aber sonntags nicht mehr
< täglich außer Sonntag um 7
= kind done

## Weck mich jeden Tag um 7, nicht mehr sonntags
> Weck mich jeden Tag um 7, nicht mehr sonntags
< täglich außer Sonntag um 7
= kind done

## Weck mich jeden Tag um 7, aber nicht mehr am Sonntag
> Weck mich jeden Tag um 7, aber nicht mehr am Sonntag
< täglich außer Sonntag um 7
= kind done

## Weck mich jeden Tag um 7, sonntags bitte nicht
> Weck mich jeden Tag um 7, sonntags bitte nicht
< täglich außer Sonntag um 7
= kind done

## Weck mich jeden Tag um 7, sonntags aber nicht
> Weck mich jeden Tag um 7, sonntags aber nicht
< täglich außer Sonntag um 7
= kind done

## Weck mich jeden Tag um 7, sonntags bitte nicht mehr
> Weck mich jeden Tag um 7, sonntags bitte nicht mehr
< täglich außer Sonntag um 7
= kind done

## without the comma
> Weck mich jeden Tag um 7 sonntags nicht mehr
< täglich außer Sonntag um 7
= kind done

## Weck mich werktags um 7, sonntags nicht mehr
> Weck mich werktags um 7, sonntags nicht mehr
< werktags um 7
= kind done

## Weck mich werktags um 7, montags nicht mehr
> Weck mich werktags um 7, montags nicht mehr
< jeden Dienstag, Mittwoch, Donnerstag und Freitag um 7
= kind done

## Weck mich jeden Montag um 7, sonntags nicht mehr
> Weck mich jeden Montag um 7, sonntags nicht mehr
< jeden Montag um 7
= kind done

## Weck mich jeden Tag um 7, am Wochenende nicht mehr
> Weck mich jeden Tag um 7, am Wochenende nicht mehr
< werktags um 7
= kind done

## Wake me every day at 7, not on Sundays anymore
@lang en
> Wake me every day at 7, not on Sundays anymore
< every day except Sunday at 7
= kind done

## Wake me every day at 7, no longer on Sundays
@lang en
> Wake me every day at 7, no longer on Sundays
< every day except Sunday at 7
= kind done

## Wake me every day at 7, but not on Sundays any more
@lang en
> Wake me every day at 7, but not on Sundays any more
< every day except Sunday at 7
= kind done

## Wake me every day at 7, Sundays no longer
@lang en
> Wake me every day at 7, Sundays no longer
< every day except Sunday at 7
= kind done

## Wake me every day at 7, Sunday excluded
@lang en
> Wake me every day at 7, Sunday excluded
< every day except Sunday at 7
= kind done

## Wake me every Monday at 7, not on Sundays anymore
@lang en
> Wake me every Monday at 7, not on Sundays anymore
< every Monday at 7
= kind done

## Erinnere mich jeden Tag um 7 an Müll, sonntags nicht mehr
> Erinnere mich jeden Tag um 7 an Müll, sonntags nicht mehr
= reminder "Müll" 2026-11-11T07:00 repeat=days:1,2,3,4,5,6

## Erinnere mich werktags um 7 an Müll, Sonntag ausgenommen
> Erinnere mich werktags um 7 an Müll, Sonntag ausgenommen
= reminder "Müll" 2026-11-11T07:00 repeat=weekdays

## Remind me every day at 7 am to take out the trash, not on Sundays anymore
@lang en
> Remind me every day at 7 am to take out the trash, not on Sundays anymore
= reminder "Take out the trash" 2026-11-11T07:00 repeat=days:1,2,3,4,5,6

# ---- nothing repeats: asked for, not guessed ----

## Weck mich um 7, sonntags nicht mehr
> Weck mich um 7, sonntags nicht mehr
< „jeden Tag außer Sonntag“
= kind failed

## Weck mich um 7, sonntags nicht
> Weck mich um 7, sonntags nicht
< „jeden Tag außer Sonntag“
= kind failed

## Weck mich um 7, am Sonntag nicht mehr
> Weck mich um 7, am Sonntag nicht mehr
< „jeden Tag außer Sonntag“
= kind failed

## Weck mich um 7, Sonntag ausgenommen
> Weck mich um 7, Sonntag ausgenommen
< „jeden Tag außer Sonntag“
= kind failed

## Weck mich um 7, sonntags ausgenommen
> Weck mich um 7, sonntags ausgenommen
< „jeden Tag außer Sonntag“
= kind failed

## Weck mich um 7, außer Sonntag
> Weck mich um 7, außer Sonntag
< „jeden Tag außer Sonntag“
= kind failed

## Weck mich um 7, außer sonntags
> Weck mich um 7, außer sonntags
< „jeden Tag außer Sonntag“
= kind failed

## Weck mich um 7, Samstag und Sonntag ausgenommen
> Weck mich um 7, Samstag und Sonntag ausgenommen
< „jeden Tag außer Sonntag“
= kind failed

## Weck mich um 7, sonntags bitte nicht mehr
> Weck mich um 7, sonntags bitte nicht mehr
< „jeden Tag außer Sonntag“
= kind failed

## without the comma, one day
> Weck mich um 7 Sonntag ausgenommen
< „jeden Tag außer Sonntag“
= kind failed

## Wake me at 7, Sunday excluded
@lang en
> Wake me at 7, Sunday excluded
< “every day except Sunday”
= kind failed

## Wake me at 7, Sundays excluded
@lang en
> Wake me at 7, Sundays excluded
< “every day except Sunday”
= kind failed

## Wake me at 7, except Sunday
@lang en
> Wake me at 7, except Sunday
< “every day except Sunday”
= kind failed

## Wake me at 7, not on Sundays anymore
@lang en
> Wake me at 7, not on Sundays anymore
< “every day except Sunday”
= kind failed

## Wake me at 7, no longer on Sundays
@lang en
> Wake me at 7, no longer on Sundays
< “every day except Sunday”
= kind failed

## Erinnere mich um 7 an Müll, sonntags nicht mehr
> Erinnere mich um 7 an Müll, sonntags nicht mehr
< „jeden Tag außer Sonntag“
= count reminder 0

## Erinnere mich um 7 an Müll, Sonntag ausgenommen
> Erinnere mich um 7 an Müll, Sonntag ausgenommen
< „jeden Tag außer Sonntag“
= count reminder 0

## Remind me at 7 am to take out the trash, Sunday excluded
@lang en
> Remind me at 7 am to take out the trash, Sunday excluded
< “every day except Sunday”
= count reminder 0

## Weck mich sonntags nicht mehr
> Weck mich sonntags nicht mehr
< Weckern nichts geändert

## Weck mich am Sonntag nicht mehr
> Weck mich am Sonntag nicht mehr
< Weckern nichts geändert

## Do not wake me on Sundays anymore
@lang en
> Do not wake me on Sundays anymore
< not changed your alarms

# ---- left out together with something that is no weekday ----

## holidays are not known
> Weck mich jeden Tag um 7, sonntags und feiertags nicht mehr
< nichts geändert

## tired is not a refusal
> Weck mich um 7, ich kann nicht mehr
< um 7:00
= kind done

# ---- what a reminder is about stays as it is ----

## Erinnere mich morgen um 9 daran, dass der Laden sonntags nicht mehr auf hat
> Erinnere mich morgen um 9 daran, dass der Laden sonntags nicht mehr auf hat
= reminder "Der Laden sonntags nicht mehr auf hat" 2026-11-11T09:00

## Erinnere mich morgen um 9 daran, Oma kommt am Sonntag nicht mehr
> Erinnere mich morgen um 9 daran, Oma kommt am Sonntag nicht mehr
= reminder "Oma kommt am Sonntag nicht mehr" 2026-11-11T09:00

## Erinnere mich am Sonntag um 9 an Müll
> Erinnere mich am Sonntag um 9 an Müll
= reminder "Müll" 2026-11-15T09:00
