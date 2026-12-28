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

## en: "What's" is "What is"
@lang en
> Add milk to my shopping list
> What's on my shopping list?
< milk
= count item 1
> What’s on my shopping list?
< milk
> Whats on my shopping list
< milk
= count item 1
> What's the time?
< It is
> What's in my notes?
= count note 0

## en: another reminder is not the answer for the first
@lang en
> Remind me to call Ben
> Remind me at 5 to take out the trash
= reminder "Take out the trash" 2026-11-10T17:00
= count reminder 1
> Remind me to call Ben
> Remind me to do it tomorrow at 9
= reminder "Call Ben" 2026-11-11T09:00

## de: another reminder is not the answer for the first
> Erinnere mich an Oma
> Erinnere mich um 5 an den Müll
= reminder "Müll" 2026-11-10T17:00
= count reminder 1
> Erinnere mich an Oma
> Nein, erinnere mich an Ben
< Ben
> morgen um 9
= reminder "Ben" 2026-11-11T09:00
= count reminder 2
> Erstelle eine Erinnerung für morgen um 9
> Erinnere mich um 6 daran, dass Mia kommt
= reminder "Mia kommt" 2026-11-10T18:00
= count reminder 3

## de: the same request with the time is the answer
> Erinnere mich an Oma
> Erinnere mich morgen um 9 daran
= reminder "Oma" 2026-11-11T09:00
> Erinnere mich an Tom
> Erinnere mich einfach morgen um 10 an ihn
= reminder "Tom" 2026-11-11T10:00
> Erinnere mich an Mia
> Kannst du mich um 5 dran erinnern?
= reminder "Mia" 2026-11-10T17:00
> Erinnere mich an die Blumen
> Erinnere mich morgen um 11, wenn es geht
= reminder "Blumen" 2026-11-11T11:00
> Erstelle eine Erinnerung für morgen um 12
> Erinnere mich an den Zahnarzt
= reminder "Zahnarzt" 2026-11-11T12:00

## de: when or on what condition is not what it is about
> Erinnere mich an Oma
> Erinnere mich um 5 daran, wenn es geht
= reminder "Oma" 2026-11-10T17:00
> Erinnere mich an Ben
> Erinnere mich um 6 daran, falls möglich
= reminder "Ben" 2026-11-10T18:00
> Erinnere mich an Mia
> Erinnere mich an diesem Abend um 7
= reminder "Mia" 2026-11-10T19:00
> Erinnere mich an die Blumen
> Erinnere mich um 8 an die Sache
= reminder "Blumen" 2026-11-10T20:00
> Erinnere mich an Tom
> Erinnere mich um 9 an der Kasse daran
= reminder "Tom" 2026-11-10T21:00
= count reminder 5

## de: a title that names a time keeps the time said before
> Erinnere mich um 5
> Erinnere mich an den Termin morgen
< 17:00
= count reminder 1
> Erinnere mich um 5
> Erinnere mich daran, dass das Spiel um 8 anfängt
< 17:00
= count reminder 2

## en: "What's" inside a sentence is what was said
@lang en
> Put What's Up magazine on the shopping list
= item "What's Up magazine"
> Okay, what's on my shopping list?
< What's Up magazine
= count item 1

## en: the time alone, however it is said
@lang en
> Remind me to call Ben
> Set the reminder to 5
= count reminder 0
> 5 pm
= reminder "Call Ben" 2026-11-10T17:00
> Remind me to call Anna
> Remind me at 6 pm to do so
= reminder "Call Anna" 2026-11-10T18:00
> Remind me to call Mia
> I want to be reminded at 7 pm
= reminder "Call Mia" 2026-11-10T19:00

## a second request behind a comma
> Setz Eier auf die Einkaufsliste, stell einen Timer auf 5 Minuten
= item "Eier" list=Einkauf open
= count item 1
= count timer 1

## the timer first
> Stell einen Timer auf 5 Minuten, setz Eier auf die Einkaufsliste
= item "Eier" list=Einkauf open
= count item 1
= count timer 1

## a reminder behind a comma
> Setz Eier auf die Liste, erinnere mich morgen um 9 an Oma
= reminder "Oma" 2026-11-11T09:00
< Auf welche Liste
> Einkauf
= item "Eier" list=Einkauf open

## two things and a request behind a comma
> Setz Eier und Milch auf die Einkaufsliste, stell einen Timer auf 5 Minuten
= count item 2
= count timer 1

## what goes on with a reminder stays in it
> Erinnere mich morgen daran, stell die Heizung an
= count reminder 1
= count timer 0

## a comma in a list is none of that
> Setz Eier, Milch und Brot auf die Einkaufsliste
= count item 3

## what stands behind a comma is what a reminder is about, and is not carried out
> Stell einen Timer auf 10 Minuten
> Erinnere mich morgen, lösch alle Timer
= count timer 1
> Erinnere mich um 8 an Oma, stopp den Timer
= count timer 1

## the same for something for a list in a reminder
> Erinnere mich in 10 Minuten, setz Milch auf die Einkaufsliste
= count item 0
= count reminder 1

## what refers back is no request of its own
@lang en
> Set a timer for 10 minutes
> Stop the timer, set it to 5 minutes
<! set for 5

