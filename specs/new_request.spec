# A request said while Iris waits for a time or a length is a request, not the answer. These begin with a question word, so
# the patterns alone tell; what only the network knows is in tests/new_requests.rs.
@now 2026-11-10T16:00

## de: a question about something else sets no reminder
> Erinnere mich an Oma
< Wann
> Wie wird das Wetter morgen?
= kind unhandled
= count reminder 0
> morgen um 9
= count reminder 0

## de: nor a timer
> Stell einen Timer
< Wie lange
> Was habe ich morgen für Termine?
= kind unhandled
= count timer 0

## de: nor an alarm
> Stell einen Wecker
> Wie wird das Wetter morgen um 8?
= kind unhandled
= alarms 0

## de: nor after the question for a date
> Weck mich an Heiligabend um 7
< An welchem Datum
> Wie wird das Wetter morgen?
= kind unhandled
= alarms 0

## de: also behind a word that could begin an answer
> Erinnere mich an Oma
> Nein, wie wird das Wetter morgen?
= kind unhandled
= count reminder 0
> Erinnere mich an Oma
> Ab wann regnet es morgen?
= kind unhandled
= count reminder 0
> Erinnere mich an Oma
> Wie wäre es mit Musik?
= kind unhandled
= count reminder 0

## de: answers with such words stay answers
> Erinnere mich an Oma
> Wie wäre es mit 9 Uhr?
= reminder "Oma" 2026-11-10T21:00
> Erinnere mich an Ben
> Was weiß ich, morgen um 5
= reminder "Ben" 2026-11-11T17:00
> Erinnere mich an die Blumen
> Wann es dir passt, morgen um 11
= reminder "Blumen" 2026-11-11T11:00

> Erinnere mich an Mia
> Wie wäre morgen um 9?
= reminder "Mia" 2026-11-11T09:00
= alarms 0
> Erinnere mich an Tom
> Was spricht gegen morgen um 10?
= reminder "Tom" 2026-11-11T10:00

## de: a short question about the question asks it again
> Erinnere mich an Oma
> Was?
< Wann soll ich
> morgen um 9
= reminder "Oma" 2026-11-11T09:00

## de: a title may be a question
> Erstelle eine Erinnerung für morgen um 9
> Was schenke ich Ben?
= reminder "Was schenke ich Ben" 2026-11-11T09:00

## de: a question may be written down
> Neue Notiz
> Wie war der Test?
= note "Wie war der Test"

## en
@lang en
> Remind me to call Ben
> What about the weather tomorrow?
= kind unhandled
= count reminder 0
> Remind me to call Ben
> How about tomorrow at 9?
= reminder "Call Ben" 2026-11-11T09:00
