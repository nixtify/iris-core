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

## several times on a day that is not understood, de
> Erinnere mich an Heiligabend um 7 und um 19 Uhr an die Tabletten
< An welchem Datum
= count reminder 0
> am 24.12.
= reminder "Tabletten" 2026-12-24T07:00
= reminder "Tabletten" 2026-12-24T19:00

## several times, and the answer names another, de
> Erinnere mich an Heiligabend um 7 und um 19 Uhr an die Tabletten
< An welchem Datum
> am 24.12. um 8
= count reminder 1
= reminder "Tabletten" 2026-12-24T08:00

## an alarm with several times on such a day, de
> Weck mich an Heiligabend um 7 und um 8
< Ich habe nichts geändert
= alarms 0

## reminder, de: a feast is the day when something else is the title
> Erinnere mich an Silvester um 7, den Müll rauszubringen
< An welchem Datum soll ich dich erinnern?
= count reminder 0
> am 31.12.
= reminder "Müll rausbringen" 2026-12-31T07:00
> Erinnere mich an Heiligabend um 18 Uhr Raketen zu kaufen
< An welchem Datum
> Erinnerung an Neujahr um 7 Müll rausbringen
< An welchem Datum
> Erinnere mich am Neujahrstag um 7 an den Müll
< An welchem Datum

## reminder, de: a feast is the title when nothing else is
> Kannst du mich bitte an Weihnachten um 7 erinnern
= reminder "Weihnachten" 2026-11-10T19:00

## reminder, de: the feast is what it is about when the day is said
> Erinnere mich am 27.12. um 7 an Silvester Raketen zu kaufen
= reminder "Silvester Raketen zu kaufen" 2026-12-27T07:00

## reminder, de: in two hours
> Erinnere mich in 2 Stunden an Silvester Raketen zu kaufen
= reminder "Silvester Raketen zu kaufen" 2026-11-10T18:00

## alarm, de: for a day
> Stell einen Wecker für den Neujahrstag um 7
< An welchem Datum
> Stell einen Wecker für den Silvestermorgen um 7
< An welchem Datum
> Stell einen Wecker für Dreikönig um 7
< An welchem Datum
> Stell einen Wecker für den Monatsersten um 7
< An welchem Datum
> Stell einen Wecker für den nächsten Werktag um 7
< An welchem Datum
> Stell einen Wecker für den Tag der Arbeit um 7
< An welchem Datum
= alarms 0

## alarm, de: the day behind the time
> Weck mich um 7 in ein paar Tagen
< An welchem Datum
> Weck mich um 7 im neuen Jahr
< An welchem Datum
> Weck mich um 7 zwischen den Jahren
< An welchem Datum
> Weck mich um 7 zum Jahreswechsel
< An welchem Datum
> Weck mich um 7 zum Schulbeginn
< An welchem Datum
> Weck mich um 7 in der ersten Januarwoche
< An welchem Datum
> Weck mich in KW 1 um 7
< An welchem Datum
= alarms 0

## alarm, de: with morgen nothing else is asked for
> Weck mich morgen um 7, ich fahre nach Berlin
= alarm 2026-11-11T07:00
> Weck mich rechtzeitig zum Frühstück um 8
= alarm 2026-11-11T08:00

## days, en: more words, and the year
@lang en
> Set an alarm for the next business day at 7
< On which date
> Wake me at 7 in a few days
< On which date
= alarms 0
> Remind me on Christmas morning at 7 to call mom
< On which date

## a date with its year, en
@lang en
> Remind me on December 28, 2027 at 9 to renew the pass
= reminder "Renew the pass" 2027-12-28T09:00

## a year behind the date belongs to it, de
> Erinnere mich am 28.12. um 18 Uhr nächstes Jahr an Geschenke
< An welchem Datum
= count reminder 0
> am 28.12.2027
= reminder "Geschenke" 2027-12-28T18:00
> Weck mich am 28.12. um 7 nächstes Jahr
< An welchem Datum
= alarms 0

## a year behind the date belongs to it, en
@lang en
> Wake me on December 28 at 7 next year
< On which date
= alarms 0

## no day at all, de
> Erinnere mich um 17 Uhr an den Tag der offenen Tür
= reminder "Tag der offenen Tür" 2026-11-10T17:00

## an alarm that goes from one time to another, de
> Stell den Wecker von 7 auf 8 um
< Ein Wecker um 7:00 Uhr, der schon in der Uhr-App steht, klingelt auch
= alarm 2026-11-11T08:00

## … with "Uhr", de
> Stell den Wecker von 7 Uhr auf 8 Uhr um
= alarm 2026-11-11T08:00

## … with halves, de
> Stell den Wecker von halb sieben auf 7:15
= alarm 2026-11-11T07:15

## … by another word, de
> Verleg den Wecker auf 8 Uhr
< Steht dein bisheriger Wecker noch in der Uhr-App, klingelt er auch
= alarm 2026-11-11T08:00

## a new alarm says nothing of an old one, de
> Stell den Wecker auf 8 Uhr
< Der Wecker steht auf morgen um 8:00 Uhr.
<! bisheriger
<! klingelt auch

## … by its time, de
> Verschiebe meinen Wecker um 7 auf 8
= alarm 2026-11-11T08:00

## … en
@lang en
> Set the alarm from 7 to 8
< An alarm at 7:00 that is already in the clock app rings as well
= alarm 2026-11-11T08:00

## … with am, en
@lang en
> Set the alarm from 7 am to 8 am
= alarm 2026-11-11T08:00

## minutes to the hour stay one time, en
@lang en
> Wake me at 10 to 8
= alarm 2026-11-11T07:50

## an alarm moved by an hour asks for the time, de
> Verschieb den Wecker um 7 um eine Stunde
< Für wann soll der Wecker klingeln?
= alarms 0
> um 8
< Ein Wecker um 7:00 Uhr, der schon in der Uhr-App steht, klingelt auch
= alarm 2026-11-11T08:00

## an alarm moved by an hour asks for the time, en
@lang en
> Set the alarm at 7 by an hour later
< What time should the alarm ring?
= alarms 0

## minutes to the hour with their unit, en
@lang en
> Set an alarm for ten minutes to eight
= alarm 2026-11-11T07:50

## … and in German
> Weck mich um 5 Minuten nach 7
= alarm 2026-11-11T07:05

## days from now are no move, en
@lang en
> Set an alarm for 10 days from now at 7 am
< On which date should the alarm ring?
= alarms 0

## a week from Monday is no move, en
@lang en
> Set an alarm for a week from Monday at 7 am
< On which date should the alarm ring?
= alarms 0

## three quarters, de
> Weck mich um dreiviertel 8
= alarm 2026-11-11T07:45

## three quarters in a word, de
> Weck mich um dreiviertel acht
= alarm 2026-11-11T07:45

## an alarm moved by a day asks for the date and keeps the time, de
> Verschieb den Wecker um 7 um einen Tag
< An welchem Datum soll der Wecker klingeln?
= alarms 0
> morgen
< Steht dein bisheriger Wecker noch in der Uhr-App, klingelt er auch
= alarm 2026-11-11T07:00

## … by two days, and by a week, de
> Verschieb den Wecker um 7 um zwei Tage
< An welchem Datum
> Verschieb den Wecker um 7 Uhr um eine Woche
< An welchem Datum
= alarms 0

## one time instead of another, de
> Stell den Wecker auf 8 statt auf 7
< Steht dein bisheriger Wecker noch in der Uhr-App
= alarm 2026-11-11T08:00

## one time instead of another, en
@lang en
> Set the alarm at 8 instead of 7
< If your alarm from before is still in the clock app
= alarm 2026-11-11T08:00

## a sentence that ends early is no move, de
> Stell einen Wecker für morgen um
<! bisheriger

## minutes to the hour with "Uhr", de
> Erinnere mich 10 Minuten vor 8 Uhr an den Bus
= reminder "Bus" 2026-11-10T19:50
> Erinnere mich um viertel vor 8 Uhr an den Zug
= reminder "Zug" 2026-11-10T19:45
