# Timers.

## digits
> Timer für 5 Minuten
< 5 Minuten
= timer "Timer" 300s

## number words
> Stell nen Timer auf zehn Minuten
= timer "Timer" 600s

## named, in one word
> Nudeltimer 8 Minuten
< Nudel
= timer "Nudel" 480s

## named, in two
> Timer für Nudeln 10 Minuten
= timer "Nudeln" 600s

## half an hour
> Stelle einen Timer auf eine halbe Stunde
= timer "Timer" 1800s

## hours and minutes
> Timer 1 Stunde 30 Minuten
= timer "Timer" 5400s

## guided
> Erstelle einen Timer
< Wie lange
= kind question
> 10 Minuten
< heißen
> Nein
= timer "Timer" 600s

## guided, a bare number is minutes
> Timer
> fünf
> ohne Namen
= timer "Timer" 300s

## cancel in the middle
> Erstelle einen Timer
> Stopp
= count timer 0

## how long is left
> Timer für 10 Minuten
@advance 4m
> Wie lange läuft der Timer noch
< 6 Minuten

## end it
> Timer für 5 Minuten
> Beende den Timer
< beendet
= count timer 0

## two timers: which one
> Timer für Nudeln 10 Minuten
> Timer für Eier 6 Minuten
> Beende den Timer
= kind question
> Eier
= count timer 1
= timer "Nudeln"

## two timers: all
> Timer für Nudeln 10 Minuten
> Timer für Eier 6 Minuten
> Beende alle Timer
= count timer 0

## nothing runs
> Wie lange läuft der Timer noch
< kein Timer

## English
@lang en
> Set a timer for 10 minutes
= timer "Timer" 600s

## English, named
@lang en
> Set a pasta timer for 8 minutes
= timer "Pasta" 480s

## a clock time for a timer is a timer until then (from the phone log)
> Erstelle mir ein Timer für 16.30 Uhr morgen
< 16:30
= timer "Timer" 2026-11-11T16:30
= count timer 1

## the clock time is not the name
> Stelle einen Timer für Nudeln bis 17 Uhr
= timer "Nudeln" 2026-11-10T17:00


## undo takes back a timer
> Timer für 5 Minuten
> Rückgängig
= count timer 0

## "sag das nochmal" repeats the last answer
> Timer für 5 Minuten
> Sag das nochmal
< Timer für 5 Minuten

## "wiederhole das" does the last thing again
> Timer für 5 Minuten
> Wiederhole das
= count timer 2

## "wiederhole das" works more than once: it repeats the request, not itself
> Timer für 5 Minuten
> Wiederhole das
> Wiederhole das
> Mach das nochmal
= count timer 4

## the same in English
@lang en
> Set a timer for 5 minutes
> Do that again
> Once more
= count timer 3
> Say that again
< 5 minutes

## what was said last counts, also when nothing was made
> Timer für 5 Minuten
> Rückgängig
> Sag das nochmal
< rückgängig gemacht

## a question that was dropped is not asked again
> Stell einen Timer
< Wie lange
> Abbrechen
> Sag das nochmal
< abgebrochen

## in the middle of a question it is the request before, and the question is gone
> Timer für 5 Minuten
> Stell einen Timer
< Wie lange
> Wiederhole das
= kind done
= count timer 2

## a new request in place of the answer is one
> Stell einen Timer
> Wie spät ist es?
> Wiederhole das
< Uhr

## nothing to repeat
> Sag das nochmal
= kind unhandled

# ---- off, in English ----

## off: Turn off the timer
@lang en
> Set a timer for 5 minutes
= count timer 1
> Turn off the timer
< cancelled
= count timer 0

## off: Turn the timer off
@lang en
> Set a timer for 5 minutes
= count timer 1
> Turn the timer off
< cancelled
= count timer 0

## off: Switch off my timer
@lang en
> Set a timer for 5 minutes
= count timer 1
> Switch off my timer
< cancelled
= count timer 0

## off: Timer off
@lang en
> Set a timer for 5 minutes
= count timer 1
> Timer off
< cancelled
= count timer 0

## off: Dismiss the timer
@lang en
> Set a timer for 5 minutes
= count timer 1
> Dismiss the timer
< cancelled
= count timer 0

## off: Can you turn off the timer?
@lang en
> Set a timer for 5 minutes
= count timer 1
> Can you turn off the timer?
< cancelled
= count timer 0

## off: one by its name
@lang en
> Set a timer for 5 minutes for pasta
> Set a timer for 10 minutes for eggs
> Turn off the pasta timer
= count timer 1
= timer "Eggs" 600s

## off: all
@lang en
> Set a timer for 5 minutes for pasta
> Set a timer for 10 minutes for eggs
> Turn off all timers
= count timer 0

## a timer whose name is about turning something off
@lang en
> Set a timer for 5 minutes to turn off the oven
= count timer 1

## another thing off, and a timer on
@lang en
> Set a timer for 5 minutes
> Turn off the light and set a timer for 10 minutes
= count timer 2

# ---- "not off" leaves it running ----

## leave: Mach den Timer nicht aus
> Timer für 5 Minuten
> Mach den Timer nicht aus
< weiter
= kind done
= count timer 1

## leave: Stopp den Timer nicht
> Timer für 5 Minuten
> Stopp den Timer nicht
< weiter
= kind done
= count timer 1

## leave: Brich den Timer nicht ab
> Timer für 5 Minuten
> Brich den Timer nicht ab
< weiter
= kind done
= count timer 1

## leave: Don't turn off the timer
@lang en
> Set a timer for 5 minutes
> Don't turn off the timer
< goes on
= kind done
= count timer 1

## leave: Don't stop the timer
@lang en
> Set a timer for 5 minutes
> Don't stop the timer
< goes on
= kind done
= count timer 1
