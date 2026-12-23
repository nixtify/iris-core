# Offline, a reminder is deleted at once only when nothing that was said speaks against it. Everything else asks, with the
# real title or "which one". Without a model there is nobody else who could notice the wrong one.
# Clock of every case: Tuesday 2026-11-10, 16:00, Europe/Berlin.

# ---- at once ----

## a whole title
> Erinnere mich um 17 Uhr an Oma
> Erinnere mich um 18 Uhr an Müll rausbringen
> Lösche die Erinnerung Oma
< „Oma“ gelöscht
= count reminder 1

## a whole title, the longest of several
> Erinnere mich um 17 Uhr an Oma
> Erinnere mich um 18 Uhr an Oma anrufen
> Lösche bitte die Erinnerung an Oma anrufen
< „Oma anrufen“ gelöscht
= reminder "Oma"
= count reminder 1

## every word said is in one title only
> Erinnere mich um 17 Uhr an Müll rausbringen
> Erinnere mich um 18 Uhr an Oma
> Lösche die Erinnerung Müll
< „Müll rausbringen“ gelöscht
= count reminder 1
> Rückgängig
= count reminder 2

## every word said, also a short one, is in one title only
> Erinnere mich um 17 Uhr an Bus nach Musterstadt
> Lösche die Erinnerung mit dem Bus
< „Bus nach Musterstadt“ gelöscht
= count reminder 0

## a title that holds everything that was said goes before a shorter one
> Erinnere mich um 17 Uhr an Oma
> Erinnere mich um 18 Uhr an Oma Geburtstag feiern
> Lösche die Erinnerung Oma Geburtstag
< „Oma Geburtstag feiern“ gelöscht
= reminder "Oma"

## a title that begins with an order
> Erinnere mich um 17 Uhr an Erste Rate zahlen
> Erinnere mich um 18 Uhr an Letzte Rate zahlen
> Lösche die Erinnerung letzte Rate
< „Letzte Rate zahlen“ gelöscht
= reminder "Erste Rate zahlen"
= count reminder 1

## the time beside the title is no name
> Erinnere mich um 17 Uhr an Müll rausbringen
> Lösche die Erinnerung Müll heute um 17 Uhr
< „Müll rausbringen“ gelöscht
= count reminder 0

## en: a whole title
@lang en
> Remind me at 5 pm to call Grandma
> Remind me at 6 pm to take out the trash
> Delete the reminder to call Grandma
< “Call Grandma”
= count reminder 1

## en: every word said is in one title only
@lang en
> Remind me at 5 pm to call Grandma
> Remind me at 6 pm to take out the trash
> Please delete my reminder about the trash
< “Take out the trash”
= count reminder 1
> Undo
= count reminder 2

# ---- asked, with the real title ----

## a word that is not in the title
> Erinnere mich um 17 Uhr an Müll rausbringen
> Lösche die Erinnerung Müll trennen
= kind question
< „Müll rausbringen“
= count reminder 1
> Ja
< „Müll rausbringen“ gelöscht
= count reminder 0
> Rückgängig
= reminder "Müll rausbringen" 2026-11-10T17:00

## a word that is not in the title, then no
> Erinnere mich um 17 Uhr an Müll rausbringen
> Lösche die Erinnerung Müll trennen
= kind question
> Nein
= kind done
<! gelöscht
= count reminder 1

## only a clear yes deletes: a no with another name
> Erinnere mich um 17 Uhr an Müll rausbringen
> Erinnere mich um 18 Uhr an Oma
> Lösche die Erinnerung Müll trennen
= kind question
> Nein, Oma
<! gelöscht
= count reminder 2

## only a clear yes deletes: a yes with a but
> Erinnere mich um 17 Uhr an Müll rausbringen
> Lösche die Erinnerung Müll trennen
= kind question
> Ja, aber nicht heute
<! gelöscht
= count reminder 1

## an order beside a name that is not in the title
> Erinnere mich um 17 Uhr an Erste Rate zahlen
> Lösche die Erinnerung letzte Rate
= kind question
< „Erste Rate zahlen“
= count reminder 1

## a word beside a whole title
> Erinnere mich um 17 Uhr an Mathe
> Lösche die Erinnerung Mathe Hausaufgabe
= kind question
< „Mathe“
= count reminder 1

## only the beginning of a word
> Erinnere mich um 17 Uhr an Arbeitsheft kaufen
> Lösche die Erinnerung Arbeit
= kind question
< „Arbeitsheft kaufen“
= count reminder 1

## only the beginning of a word: Zahn
> Erinnere mich um 17 Uhr an den Zahnarzt
> Erinnere mich um 18 Uhr an Oma
> Lösche die Erinnerung Zahn
= kind question
< „Zahnarzt“
> Ja
= reminder "Oma"
= count reminder 1

## a time in the title alone names nothing
> Erinnere mich morgen an Übung 8 rechnen um 9 Uhr
> Lösche die Erinnerung um 8 Uhr
= kind question
= count reminder 1

## a new request instead of a yes leaves it alone
> Erinnere mich um 17 Uhr an Müll rausbringen
> Lösche die Erinnerung Müll trennen
= kind question
> Stell einen Timer auf 5 Minuten
= count timer 1
= count reminder 1
> Ja
= count reminder 1

## en: a word that is not in the title
@lang en
> Remind me at 5 pm to take out the trash
> Delete the reminder to sort the trash
= kind question
< “Take out the trash”
= count reminder 1
> Yes
= count reminder 0
> Undo
= count reminder 1

## en: a word that is not in the title, then no
@lang en
> Remind me at 5 pm to take out the trash
> Delete the reminder to sort the trash
> No
= kind done
= count reminder 1

## en: only the beginning of a word
@lang en
> Remind me at 5 pm to buy a workbook
> Delete the reminder work
= kind question
< workbook
= count reminder 1

# ---- which one ----

## several fit
> Erinnere mich um 17 Uhr an Müll rausbringen
> Erinnere mich um 18 Uhr an Müll trennen
> Lösche die Erinnerung Müll
< Welche Erinnerung
= count reminder 2
> Müll rausbringen
< „Müll rausbringen“ gelöscht
= count reminder 1

## nothing fits
> Erinnere mich um 17 Uhr an den Zahnarzt
> Lösche die Erinnerung Arbeit
< Welche Erinnerung
= count reminder 1
> Die Arbeit
< nicht gefunden
= count reminder 1

## the answer to "which one" is asked about too
> Erinnere mich um 17 Uhr an Müll rausbringen
> Erinnere mich um 18 Uhr an Oma
> Lösche eine Erinnerung
< Welche Erinnerung
> Müll trennen
= kind question
< „Müll rausbringen“
> Ja
= reminder "Oma"
= count reminder 1

## the first one is no name
> Erinnere mich um 17 Uhr an Erste Hilfe Kurs
> Erinnere mich um 18 Uhr an Oma
> Lösche die erste Erinnerung
< Welche Erinnerung
= count reminder 2

## the last one is no name
> Erinnere mich um 17 Uhr an Letzte Rate zahlen
> Erinnere mich um 18 Uhr an Oma
> Lösche die letzte Erinnerung
< Welche Erinnerung
= count reminder 2

## the new one is no name
> Erinnere mich um 17 Uhr an Neue Reifen
> Lösche die neue Erinnerung
< Welche Erinnerung
= count reminder 1

## a number alone is no name
> Erinnere mich um 17 Uhr an Übung 2
> Erinnere mich um 18 Uhr an Oma
> Lösche Erinnerung 2
< Welche Erinnerung
= count reminder 2

## en: the first one is no name
@lang en
> Remind me at 5 pm to go to the first aid course
> Remind me at 6 pm to call Grandma
> Delete the first reminder
< Which reminder
= count reminder 2

## en: several fit
@lang en
> Remind me at 5 pm to call Grandma
> Remind me at 6 pm to call the plumber
> Delete the reminder call
< Which reminder
= count reminder 2

## en: nothing fits
@lang en
> Remind me at 5 pm to see the dentist
> Delete the reminder work
< Which reminder
= count reminder 1
