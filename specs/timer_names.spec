# Which timer a sentence means without a model. Ending, pausing or extending one happens at once only when the sentence
# names it, or names none and only one runs. A name that does not fit is asked about: nobody else would notice.

# ---- the only timer has another name ----

## ending
> Timer 10 Minuten Eier
> Lösche den Timer Nudeln
= kind question
< Meinst du den Timer „Eier“?
= count timer 1
> Ja
< Eier-Timer beendet
= count timer 0

## ending: no
> Timer 10 Minuten Eier
> Stopp den Nudeltimer
= kind question
> Nein
< wie er ist
= timer "Eier" 600s

## ending: another sentence is a request of its own
> Timer 10 Minuten Eier
> Lösche den Timer Nudeln
> Wie lange läuft der Timer noch?
< 10 Minuten
= count timer 1

## ending: undo after the yes
> Timer 10 Minuten Eier
> Lösche den Timer Nudeln
> Ja
> Rückgängig
= timer "Eier" 600s

## pausing
> Timer 10 Minuten Eier
> Pausiere den Timer Nudeln
< Meinst du den Timer „Eier“?
> Ja
< Eier angehalten

## extending keeps the length for the yes
> Timer 10 Minuten Eier
> Verlängere den Timer Nudeln um 5 Minuten
< Meinst du den Timer „Eier“?
= timer "Eier" 600s
> Ja
< noch 15 Minuten

## restarting
> Timer 10 Minuten Eier
> Starte den Timer Nudeln neu
= kind question
< Meinst du den Timer „Eier“?

## the only timer has no name
> Timer 10 Minuten
> Lösche den Timer Nudeln
= kind question
< ohne Namen
= count timer 1
> Ja
= count timer 0

## a sequence
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
> Lösche den Timer Eier
< Meinst du den Timer „Kochen“?
> Ja
= count timer 0

# ---- only part of the name fits ----

## the beginning of a word
> Timer 10 Minuten Ei
> Lösche den Timer Eis
< Meinst du den Timer „Ei“?
= count timer 1

## something else is said next to the name
> Timer 10 Minuten Eier
> Timer 12 Minuten Reis
> Lösche den Timer Eier hart
< Meinst du den Timer „Eier“?
= count timer 2

## "not" is never overheard
> Timer 10 Minuten Eier
> Stopp den Timer Eier nicht
= count timer 1
> Pausiere den Timer Eier nicht
= timer "Eier" 600s

# ---- the longer name ----

## only the one that was named
> Timer 10 Minuten Ei
> Timer 12 Minuten Ei hart
> Lösche den Timer Ei hart
= count timer 1
= timer "Ei" 600s

## every word that was said stands in one name
> Timer 10 Minuten Nudeln kochen
> Timer 12 Minuten Reis
> Lösche den Timer Nudeln
= count timer 1
= timer "Reis" 720s

# ---- still at once ----

## without a name
> Timer 10 Minuten Eier
> Lösche den Timer
= count timer 0

## without a name, politely
> Timer 10 Minuten Eier
> Kannst du bitte den Timer jetzt ausmachen
= count timer 0

## without a name, with its length
> Timer 10 Minuten Eier
> Lösche den Timer für 10 Minuten
= count timer 0

## by its name
> Timer 10 Minuten Eier
> Lösche den Timer Eier
= count timer 0

## by a word made of its name
> Timer 10 Minuten Nudeln
> Beende den Nudeltimer
= count timer 0

## by its name, pausing
> Timer 10 Minuten Nudeln
> Timer 12 Minuten Eier
> Pausiere den Timer Nudeln
< Nudeln angehalten

## two names
> Timer 10 Minuten Nudeln
> Timer 12 Minuten Eier
> Timer 15 Minuten Reis
> Lösche die Timer Nudeln und Eier
= count timer 1
= timer "Reis" 900s

## several, and none of that name
> Timer 10 Minuten Nudeln
> Timer 12 Minuten Eier
> Lösche den Timer Reis
< Welchen Timer soll ich beenden: Nudeln, Eier?
= count timer 2
> Eier
= count timer 1

# ---- all but one ----

## nothing ends
> Timer 10 Minuten Nudeln
> Timer 12 Minuten Eier
> Stopp alle Timer außer Nudeln
= count timer 2
> Lösche alle Timer bis auf die Eier
= count timer 2
> Stopp alle Timer, nur nicht die Nudeln
= count timer 2

## with only one
> Timer 10 Minuten Nudeln
> Stopp alle Timer außer Nudeln
= count timer 1
> Stopp alle Timer außer Eier
= count timer 1

# ---- words around the request are no name ----

## Okay stopp den Timer
> Timer 10 Minuten Eier
> Okay stopp den Timer
= count timer 0

## Ok, lösch den Timer
> Timer 10 Minuten Eier
> Ok, lösch den Timer
= count timer 0

## Alles klar, stopp den Timer
> Timer 10 Minuten Eier
> Alles klar, stopp den Timer
= count timer 0

## So, stopp den Timer
> Timer 10 Minuten Eier
> So, stopp den Timer
= count timer 0

## Lösche den Timer, den brauche ich nicht mehr
> Timer 10 Minuten Eier
> Lösche den Timer, den brauche ich nicht mehr
= count timer 0

## Stopp jetzt endlich den Timer
> Timer 10 Minuten Eier
> Stopp jetzt endlich den Timer
= count timer 0

## Lösche den letzten Timer
> Timer 10 Minuten Eier
> Lösche den letzten Timer
= count timer 0

## Also gut, beende den Timer
> Timer 10 Minuten Eier
> Also gut, beende den Timer
= count timer 0

## Pausiere den Timer für einen Moment
> Timer 10 Minuten Eier
> Pausiere den Timer für einen Moment
< Eier angehalten

## such a word can still be a name
> Timer 10 Minuten Eier
> Timer 12 Minuten Moment
> Lösche den Timer Moment
= count timer 1
= timer "Eier" 600s

## with several, such a word names none
> Timer 10 Minuten Eier
> Timer 12 Minuten Reis
> Okay stopp den Timer
= kind question
= count timer 2

## "alles klar" does not ask for all of them
> Timer 10 Minuten Eier
> Timer 12 Minuten Reis
> Alles klar, stopp den Timer
= kind question
= count timer 2
> Alles klar, stopp alle Timer
= count timer 0

# ---- another ending of the same word ----

## the name came from "Nudeltimer"
> Stell einen Nudeltimer auf 10 Minuten
> Stopp den Timer für die Nudeln
= count timer 0

## the other way round
> Timer 10 Minuten Nudeln
> Stopp den Timer für die Nudel
= count timer 0

## only one of two
> Stell einen Nudeltimer auf 10 Minuten
> Timer 12 Minuten Reis
> Pausiere den Timer für die Nudeln
< Nudel angehalten

## the word as it was said goes before
> Timer 10 Minuten Nudel
> Timer 12 Minuten Nudeln
> Lösche den Timer Nudeln
= count timer 1
= timer "Nudel" 600s

# ---- English ----

## ending
@lang en
> Set a timer for 10 minutes for eggs
> Cancel the pasta timer
= kind question
< Do you mean the timer “Eggs”?
= count timer 1
> Yes
= count timer 0

## ending: no
@lang en
> Set a timer for 10 minutes for eggs
> Delete the timer pasta
> No
< as it is
= timer "Eggs" 600s

## pausing and extending
@lang en
> Set a timer for 10 minutes for eggs
> Pause the pasta timer
< Do you mean the timer “Eggs”?
> No
> Extend the pasta timer by 5 minutes
> Yes
< 15 minutes left

## without a name
@lang en
> Set a timer for 10 minutes for eggs
> Could you please stop the timer now
= count timer 0

## by its name
@lang en
> Set a timer for 10 minutes for eggs
> Cancel the eggs timer
= count timer 0

## the only timer has no name
@lang en
> Set a timer for 10 minutes
> Cancel the pasta timer
< without a name
= count timer 1

## OK stop the timer
@lang en
> Set a timer for 10 minutes for eggs
> OK stop the timer
= count timer 0

## Okay, cancel the timer
@lang en
> Set a timer for 10 minutes for eggs
> Okay, cancel the timer
= count timer 0

## Alright, stop the timer
@lang en
> Set a timer for 10 minutes for eggs
> Alright, stop the timer
= count timer 0

## Stop the timer, I don't need it anymore
@lang en
> Set a timer for 10 minutes for eggs
> Stop the timer, I don't need it anymore
= count timer 0

## Finally stop the timer
@lang en
> Set a timer for 10 minutes for eggs
> Finally stop the timer
= count timer 0

## Cancel the last timer
@lang en
> Set a timer for 10 minutes for eggs
> Cancel the last timer
= count timer 0

## So stop the timer
@lang en
> Set a timer for 10 minutes for eggs
> So stop the timer
= count timer 0

## Pause the timer for a moment
@lang en
> Set a timer for 10 minutes for eggs
> Pause the timer for a moment
< Eggs

## Restart the timer from the beginning
@lang en
> Set a timer for 10 minutes for eggs
> Restart the timer from the beginning
< Eggs
= kind done

## another ending of the same word
@lang en
> Set a timer for 10 minutes for eggs
> Cancel the timer for the egg
= count timer 0

## all but one
@lang en
> Set a timer for 10 minutes for pasta
> Set a timer for 12 minutes for eggs
> Stop all timers except pasta
= count timer 2
> Cancel all timers but the pasta one
= count timer 2

# ---- a name that is also a word of a command, or a number ----

## no other one is ended: Lösche den Timer Pause
> Timer 10 Minuten Eier
> Lösche den Timer Pause
= kind question
< Meinst du den Timer „Eier“?
= timer "Eier" 600s

## no other one is ended: Lösche den Timer Moment
> Timer 10 Minuten Eier
> Lösche den Timer Moment
= kind question
< Meinst du den Timer „Eier“?
= timer "Eier" 600s

## no other one is ended: Stopp den Timer namens Pause
> Timer 10 Minuten Eier
> Stopp den Timer namens Pause
= kind question
< Meinst du den Timer „Eier“?
= timer "Eier" 600s

## no other one is ended: Beende den Timer für die Pause
> Timer 10 Minuten Eier
> Beende den Timer für die Pause
= kind question
< Meinst du den Timer „Eier“?
= timer "Eier" 600s

## no other one is ended: Lösche den Pause Timer
> Timer 10 Minuten Eier
> Lösche den Pause Timer
= kind question
< Meinst du den Timer „Eier“?
= timer "Eier" 600s

## no other one is ended: Stopp den Timer Ende
> Timer 10 Minuten Eier
> Stopp den Timer Ende
= kind question
< Meinst du den Timer „Eier“?
= timer "Eier" 600s

## no other one is ended: Lösche den Timer 2
> Timer 10 Minuten Eier
> Lösche den Timer 2
= kind question
< Meinst du den Timer „Eier“?
= timer "Eier" 600s

## nor extended
> Timer 10 Minuten Eier
> Verlängere den Timer Pause um 5 Minuten
= kind question
< Meinst du den Timer „Eier“?

## a number behind "um" is none
> Timer 10 Minuten Eier
> Verlängere den Timer um 5
< Um wie viel soll ich ihn verlängern?

## with several, it is asked which
> Timer 10 Minuten Eier
> Timer 12 Minuten Reis
> Lösche den Timer Pause
= kind question
= count timer 2

## the one of that name is ended
> Timer 10 Minuten Eier
> Timer 12 Minuten Pause
> Lösche den Timer Pause
= count timer 1
= timer "Eier" 600s

## the one of that name is ended, name first
> Timer 10 Minuten Eier
> Timer 12 Minuten Pause
> Lösche den Pause Timer
= count timer 1
= timer "Eier" 600s

## no name: Pausiere den Timer für den Moment
> Timer 10 Minuten Eier
> Pausiere den Timer für den Moment
= kind done
< Eier angehalten

## no name: Pause den Timer
> Timer 10 Minuten Eier
> Pause den Timer
= kind done
< Eier angehalten

## no name: Pausiere den Timer einen Moment
> Timer 10 Minuten Eier
> Pausiere den Timer einen Moment
= kind done
< Eier angehalten

## no name: Moment, pausiere den Timer
> Timer 10 Minuten Eier
> Moment, pausiere den Timer
= kind done
< Eier angehalten

## no name: Pausiere den Timer, Moment
> Timer 10 Minuten Eier
> Pausiere den Timer, Moment
= kind done
< Eier angehalten

## no name: Stopp den Timer jetzt bitte
> Timer 10 Minuten Eier
> Stopp den Timer jetzt bitte
= count timer 0

## no other one is ended: Cancel the pause timer
@lang en
> Set a timer for 10 minutes for eggs
> Cancel the pause timer
= kind question
< Do you mean the timer “Eggs”?
= timer "Eggs" 600s

## no other one is ended: Delete the timer pause
@lang en
> Set a timer for 10 minutes for eggs
> Delete the timer pause
= kind question
< Do you mean the timer “Eggs”?
= timer "Eggs" 600s

## no other one is ended: Stop the timer called step
@lang en
> Set a timer for 10 minutes for eggs
> Stop the timer called step
= kind question
< Do you mean the timer “Eggs”?
= timer "Eggs" 600s

## no other one is ended: Cancel the timer 2
@lang en
> Set a timer for 10 minutes for eggs
> Cancel the timer 2
= kind question
< Do you mean the timer “Eggs”?
= timer "Eggs" 600s

## no other one is ended: Cancel the run timer
@lang en
> Set a timer for 10 minutes for eggs
> Cancel the run timer
= kind question
< Do you mean the timer “Eggs”?
= timer "Eggs" 600s

## the one of that name is ended
@lang en
> Set a timer for 10 minutes for eggs
> Set a timer for 12 minutes called pause
> Cancel the pause timer
= count timer 1
= timer "Eggs" 600s

## no name: Pause the timer for the moment
@lang en
> Set a timer for 10 minutes for eggs
> Pause the timer for the moment
= kind done
< Eggs paused

## no name: Pause timer
@lang en
> Set a timer for 10 minutes for eggs
> Pause timer
= kind done
< Eggs paused

## no name: Please pause the timer
@lang en
> Set a timer for 10 minutes for eggs
> Please pause the timer
= kind done
< Eggs paused

# ---- a clause beside the request, that says why ----

## it names the only timer
> Stell einen Nudeltimer auf 10 Minuten
> Die Nudeln sind noch nicht fertig, verlängere den Timer um 5 Minuten
= kind done
< noch 15 Minuten

## it names another one
> Timer 10 Minuten Eier
> Die Nudeln sind noch nicht fertig, verlängere den Timer um 5 Minuten
= kind question
< Meinst du den Timer „Eier“?

## it names one of two
> Stell einen Nudeltimer auf 10 Minuten
> Timer 12 Minuten Reis
> Die Nudeln sind noch nicht fertig, verlängere den Timer um 5 Minuten
= kind question
< Meinst du den Timer „Nudel“?

## the request names another one than the clause
> Stell einen Nudeltimer auf 10 Minuten
> Timer 12 Minuten Reis
> Stopp den Timer Reis, die Nudeln sind noch nicht fertig
= kind done
= count timer 1
= timer "Nudel" 600s

## the one of two that is not to be forgotten is not ended
> Timer 10 Minuten Eier
> Timer 12 Minuten Nudeln
> Stopp den Timer, vergiss nicht die Nudeln
= kind question
< Meinst du den Timer „Nudeln“?
= count timer 2

## nor is it, said first
> Timer 10 Minuten Eier
> Timer 12 Minuten Nudeln
> Vergiss nicht die Nudeln, lösche den Timer
= kind question
= count timer 2

## nor are both
> Timer 10 Minuten Eier
> Timer 12 Minuten Nudeln
> Stopp den Timer, vergiss nicht die Eier und die Nudeln
= kind question
= count timer 2

## a reason without a comma is in the request, and so is the wrong name
> Timer 10 Minuten
> Lösche den Timer Reis der noch nicht fertig ist
= kind question
= count timer 1

## the clause does not hide a wrong name
> Timer 10 Minuten Eier
> Stopp den Timer Reis, die Eier sind noch nicht fertig
= kind question
= count timer 1

## the clause names none of two
> Timer 10 Minuten Eier
> Timer 12 Minuten Reis
> Ich kann gerade nicht, pausiere den Timer
= kind question
= count timer 2

## it names the only timer
@lang en
> Set a timer for 10 minutes for pasta
> The pasta isn't done yet, extend the timer by 5 minutes
= kind done
< 15 minutes left

## the request names another one than the clause
@lang en
> Set a timer for 10 minutes for eggs
> Set a timer for 12 minutes for rice
> Stop the rice timer, the eggs aren't done yet
= count timer 1
= timer "Eggs" 600s
