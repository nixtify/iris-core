# A day that was named but is not understood: Iris asks for the date instead of taking the next 7 o'clock.
@now 2026-11-10T16:00

## alarm, de: the day is asked for, the clock is kept
> Weck mich an Heiligabend um 7
< An welchem Datum soll der Wecker klingeln?
= alarms 0
> am 24.12.
< Soll ich dich stattdessen
= alarms 0
> ja
= reminder "Wecker" 2026-12-24T07:00

## alarm, de: an answer without a day asks again
> Weck mich Mittwoch nächster Woche um 7
< An welchem Datum
> um 8
< An welchem Datum
= alarms 0
> morgen
= alarm 2026-11-11T08:00

## alarm, de: days that are not understood set nothing
> Weck mich in einem Monat um 7
< An welchem Datum
> Weck mich übernächsten Montag um 7
< An welchem Datum
> Weck mich am ersten Feiertag um 7
< An welchem Datum
> Weck mich am 24. um 7
< An welchem Datum
> Weck mich nächste Woche Mittwoch um 7
< An welchem Datum
> Weck mich Montag in einer Woche um 7
< An welchem Datum
> Weck mich an Mariä Lichtmess um 7
< An welchem Datum
> Weck mich um 7 an Mariä Lichtmess
< An welchem Datum
> Weck mich am Wochenende um 7
< An welchen Tagen und wie oft
> Stell den Wecker für Silvester auf 7
< An welchem Datum
= alarms 0

## alarm, de: days that count from today
> Weck mich in drei Tagen um 7
< am Freitag um 7:00
= alarms 0

## alarm, de: morgen in einer Woche
> Weck mich morgen in einer Woche um 7
< am 18.11. um 7:00
= alarms 0

## alarm, de: no question for what is not a day
> Weck mich am besten um 7
< morgen um 7:00
> Weck mich um 7, damit ich den Bus kriege
< morgen um 7:00
> Weck mich um 7 zum Training
< morgen um 7:00
> Schatz, weck mich um 7
< morgen um 7:00
> Weck mich um 7 und mach das Licht aus
= alarm 2026-11-11T07:00
> Weck mich morgen um 7, vor dem Urlaub muss ich packen
< morgen um 7:00

## alarm, de: a second request in the sentence is kept
> Weck mich an Heiligabend um 7 und erinnere mich morgen um 8 an Müll
< Welchen Tag du meinst
= alarms 0
= reminder "Müll" 2026-11-11T08:00

## reminder, de: the day is asked for, title and clock are kept
> Erinnere mich an Heiligabend um 7 an den Müll
< An welchem Datum soll ich dich erinnern?
= count reminder 0
> am 24.12.
= reminder "Müll" 2026-12-24T07:00

## reminder, de: the answer may change the time as well
> Erinnere mich an Heiligabend um 7 an den Müll
< An welchem Datum
> am 24.12. um 8
= reminder "Müll" 2026-12-24T08:00

## alarm, de: the answer may change the time as well
> Weck mich nächste Woche um 7
< An welchem Datum
> morgen um 8
= alarm 2026-11-11T08:00

## reminder, de: without a title it asks for that after the day
> Erinnere mich nächste Woche um 7
< An welchem Datum
> am 18.11.
= count reminder 0
> Müll
= reminder "Müll" 2026-11-18T07:00

## reminder, de: an answer without a day asks again
> Erinnere mich nächste Woche Mittwoch an den Müll
< An welchem Datum
> um 8
< An welchem Datum
= count reminder 0
> am 18.11.
= reminder "Müll" 2026-11-18T08:00

## reminder, de: in zwei Wochen um 7
> Erinnere mich in zwei Wochen um 7 an den Müll
= reminder "Müll" 2026-11-24T07:00

## reminder, de: a day in what it is about is no question
> Erinnere mich morgen um 9 an die Reise nächste Woche
= reminder "Reise nächste Woche" 2026-11-11T09:00

## reminder, de: Geschenke für Weihnachten
> Erinnere mich um 18 Uhr Geschenke für Weihnachten zu kaufen
= reminder "Geschenke für Weihnachten zu kaufen" 2026-11-10T18:00

## reminder, de: vor dem Urlaub
> Erinnere mich morgen um 8, vor dem Urlaub die Pflanzen zu gießen
= reminder "Vor dem Urlaub die Pflanzen zu gießen" 2026-11-11T08:00

## moving a reminder, de
> Erinnere mich morgen um 9 an die Reise nächste Woche
> Verschiebe die Erinnerung Reise nächste Woche auf 10 Uhr
= reminder "Reise nächste Woche" 2026-11-11T10:00
> Verschiebe die Erinnerung Reise auf Mittwoch nächster Woche um 7
< Welchen Tag du meinst
= reminder "Reise nächste Woche" 2026-11-11T10:00

## alarm, en
@lang en
> Wake me on Christmas Eve at 7
< On which date should the alarm ring?
= alarms 0
> Wake me a week from tomorrow at 7
< On which date
> Wake me on the 24th at 7
< On which date
> Wake me next week at 7
< On which date
= alarms 0
> tomorrow
= alarm 2026-11-11T07:00
> Wake me at 7 so I catch the bus
< tomorrow at 7:00

## reminder, en
@lang en
> Remind me a week from tomorrow at 7 to take out the trash
< On which date should I remind you?
= count reminder 0
> on November 18
= reminder "Take out the trash" 2026-11-18T07:00

## reminder, en: for Christmas
@lang en
> Remind me at 6 pm to buy presents for Christmas
= reminder "Buy presents for Christmas" 2026-11-10T18:00
