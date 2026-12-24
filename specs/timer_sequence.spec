# Timer sequences without a model: running one can be handled, starting one needs the model. `@call` is what the model
# would call. How a sequence moves is in timer_sequence.json, which the app's tests read too.

# ---- several lengths in one sentence are never one timer (they were added up before) ----

## one after the other
> Timer erst 10 Minuten Nudeln, dann 5 Minuten ziehen lassen
= kind failed
< KI-Modell
= count timer 0

## joined by "und dann"
> Stell einen Timer auf 10 Minuten und dann auf 5 Minuten
= kind failed
= count timer 0

## two at once
> Timer 10 Minuten Nudeln und 6 Minuten Eier
= kind failed
< einzeln
= count timer 0

## rounds
> Timer 8 Runden 20 Sekunden Übung 10 Sekunden Pause
= kind failed
= count timer 0

## rounds of one length
> Timer 5 Runden je 30 Sekunden
= kind failed
= count timer 0

## as the answer to "how long?"
> Erstelle einen Timer
> erst 10 Minuten, dann 5 Minuten
= kind failed
= count timer 0

## English
@lang en
> Set a timer for 10 minutes and then 5 minutes
= kind failed
< AI model
= count timer 0

## a length of two parts is one
> Timer für 1 Stunde und 30 Minuten
= timer "Timer" 5400s

## asked for by its name
> Starte eine Abfolge zum Kochen
= kind failed
< KI-Modell

# ---- a running sequence ----

## what is left, of the step and of the whole
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
< Kochen läuft: 2 Schritte, zusammen 15 Minuten
= timer "Kochen" 600s step=1
= planned 1
@advance 4m
> Wie lange läuft der Timer noch
< Kochen (Nudeln, Schritt 1 von 2): noch 6 Minuten. Insgesamt noch 11 Minuten.

## by the name of a step
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
> Timer für 20 Minuten
> Wie lange noch die Nudeln?
< Kochen
<! 20 Minuten

## a timer of that name goes before the step
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
> Timer Nudeln 8 Minuten
> Wie lange noch die Nudeln?
< Nudeln: noch 8 Minuten
<! Kochen

## a question about something else is none about timers
> Timer für 20 Minuten
> Wie lange noch bis Weihnachten?
= kind unhandled

## it goes on by itself
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
@advance 10m
@fire Kochen
= timer "Kochen" 300s step=2
= timer "Kochen" 2026-11-10T16:15
@advance 5m
@fire Kochen
= count timer 0

## asked while its alert is late, it tells where it stands
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
@advance 12m
> Wie lange läuft die Abfolge noch
< Schritt 2 von 2): noch 3 Minuten

## next step
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
@advance 4m
> Nächster Schritt
< ziehen lassen, Schritt 2 von 2) läuft, noch 5 Minuten
= timer "Kochen" 2026-11-10T16:09
= planned 1
> Weiter zum nächsten Schritt
< Kochen ist fertig
= count timer 0
= planned 0

## a step that waits
@call timer.sequence {"label": "Nudeln", "steps": [{"name": "Wasser", "seconds": 480, "wait": true}, {"name": "kochen", "seconds": 600}]}
@advance 8m
@fire Nudeln
= count timer 1
@advance 3m
> Wie lange läuft der Timer noch
< wartet auf dich
> Weiter
< Schritt 2 von 2) läuft weiter, noch 10 Minuten
= timer "Nudeln" 2026-11-10T16:21

## pause, go on, longer, from the beginning
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
@advance 4m
> Pausiere die Abfolge
< angehalten, noch 6 Minuten
@advance 30m
> Weiter
< läuft weiter, noch 6 Minuten
> Verlängere den Timer um 2 Minuten
< noch 8 Minuten
> Nächster Schritt
> Starte die Abfolge von vorn
< neu gestartet: 15 Minuten
= timer "Kochen" 600s step=1

## end it
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
> Beende die Abfolge
< Kochen beendet
= count timer 0
= planned 0

## "the sequence" means no plain timer
> Timer für 20 Minuten
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
> Stopp die Abfolge
= count timer 1
= timer "Timer" 1200s

## not off
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
> Stopp die Abfolge nicht
= count timer 1

## another timer's name does not end the only sequence
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
> Lösche den Timer Eier
= kind question
< Kochen
> Nein
= count timer 1
> Pausiere den Eiertimer
= kind question
> Eier
= kind unhandled
= count timer 1
> Verlängere den Timer Eier um 5 Minuten
= kind question
= timer "Kochen" 2026-11-10T16:10
> Ja
= timer "Kochen" 2026-11-10T16:15
> Lösche den Timer Eier
> Ja
= count timer 0

## a step's name does mean it, and so does none at all
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
> Pausiere bitte jetzt den Timer
< angehalten
> Lösche den Timer Nudeln
= count timer 0

## another timer's name does not end the only sequence, English
@lang en
@call timer.sequence {"label": "Cooking", "steps": [{"name": "Pasta", "seconds": 600}, {"name": "rest", "seconds": 300}]}
> Cancel the egg timer
= kind question
< Cooking
> No
= count timer 1
> Cancel my timer please
= count timer 0

## two sequences: which one
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ruhen", "seconds": 300}]}
@call timer.sequence {"label": "Backen", "steps": [{"name": "Teig", "seconds": 600}, {"name": "ruhen", "seconds": 300}]}
> Nächster Schritt
= kind question
> Backen
= timer "Backen" step=2
= timer "Kochen" step=1

## a step named like a command is not meant by the command
@call timer.sequence {"label": "Training", "rounds": 2, "steps": [{"name": "Übung", "seconds": 20}, {"name": "Pause", "seconds": 10}]}
> Timer für 20 Minuten
> Pause den Timer
= kind question

## nothing runs: the words are free for others
> Nächster Schritt
= kind unhandled
> Weiter
= kind unhandled
> Stopp die Abfolge
= kind unhandled

## a plain timer has no next step
> Timer für 20 Minuten
> Nächster Schritt
= kind unhandled

## the phone cannot ring for it
@ring denied
@call timer.sequence {"steps": [{"seconds": 600}, {"seconds": 300}]}
= kind failed
< Benachrichtigungen
= count timer 0

# ---- undo ----

## taking back its start, before and after it went on
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 300}, {"name": "ziehen lassen", "seconds": 300}]}
@advance 5m
@fire Kochen
= timer "Kochen" step=2
> Rückgängig
= count timer 0
= planned 0

## a skipped step comes back with what was left of it
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 1200}]}
@advance 8m
> Nächster Schritt
@advance 5m
> Rückgängig
< rückgängig gemacht
= timer "Kochen" 2026-11-10T16:15 step=1

## not once it went on by itself
@call timer.sequence {"label": "Kochen", "steps": [{"name": "a", "seconds": 600}, {"name": "b", "seconds": 60}, {"name": "c", "seconds": 600}]}
> Nächster Schritt
@advance 1m
@fire Kochen
> Rückgängig
= kind failed
< nicht mehr zurücknehmen
= timer "Kochen" 2026-11-10T16:11 step=3
= planned 2

## English
@lang en
@call timer.sequence {"label": "Cooking", "steps": [{"name": "Pasta", "seconds": 600, "wait": true}, {"name": "rest", "seconds": 300}]}
@advance 10m
@fire Cooking
> How long is left on the timer
< waiting for you
> Continue
< step 2 of 2
> How much longer for the rest?
< 5 minutes
> Pause the sequence
< paused
> Next step
< finished
= count timer 0

# ---- "not" in front of several lengths ----

## no timer: with two units
> Stell keinen Timer auf 10 Minuten und dann 5 Minuten
= kind done
< keinen Timer gestellt
= count timer 0

## no timer: with one unit for both
> Stell den Timer nicht auf 10, dann 5 Minuten
= kind done
< keinen Timer gestellt
= count timer 0

## no timer: with names
> Stell keinen Timer erst auf 10 Minuten Nudeln, dann 5 Minuten ziehen lassen
= kind done
= count timer 0

## no timer: rounds
> Keinen Timer für 8 Runden 20 Sekunden
= kind done
= count timer 0

## without the word timer nothing is set either
> Stell nicht 10, dann 5 Minuten
= count timer 0

## "not this but those": several are wanted after all
> Stell den Timer nicht auf 10, sondern erst 5 Minuten, dann 3 Minuten
= kind failed
< KI-Modell
= count timer 0

## no sequence
> Starte keine Abfolge
= kind done
= count timer 0

## English: no timer
@lang en
> Don't set a timer for 10, then 5 minutes
= kind done
< not set a timer
= count timer 0

## English: with two units
@lang en
> Don't set a timer for 10 minutes and then 5 minutes
= kind done
= count timer 0

## English: no sequence
@lang en
> Don't start a sequence
= kind done
= count timer 0

## English: several are wanted after all
@lang en
> Don't set a timer for 10 minutes but for 5 minutes and then 3 minutes
= kind failed
= count timer 0

# ---- one unit for two lengths ----

## German
> Timer 10, dann 5 Minuten
= kind failed
< KI-Modell
= count timer 0

## with "first", "and" and a preposition
> Stell einen Timer erst auf zehn und dann auf fünf Minuten
= kind failed
= count timer 0

## English
@lang en
> Set a timer for 10, then 5 minutes
= kind failed
= count timer 0

# ---- "not" and a sequence that runs ----

## it goes on
@call timer.sequence {"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]}
> Stopp die Abfolge nicht
< läuft weiter
= timer "Kochen" 600s step=1
> Stopp nicht die Abfolge
= timer "Kochen" 600s step=1
> Die Abfolge noch nicht beenden
= timer "Kochen" 600s step=1
> Pausiere die Abfolge nicht
< läuft weiter
= timer "Kochen" 600s step=1
> Verlängere die Abfolge nicht um 5 Minuten
< läuft weiter
= timer "Kochen" 600s step=1
> Timer nicht stoppen
= timer "Kochen" 600s step=1
> Überspring den Schritt nicht
= timer "Kochen" 600s step=1
> Nicht zum nächsten Schritt
= timer "Kochen" 600s step=1
> Noch nicht weiter
= timer "Kochen" 600s step=1

## English
@lang en
@call timer.sequence {"label": "Cooking", "steps": [{"name": "Pasta", "seconds": 600}, {"name": "resting", "seconds": 300}]}
> Don't stop the sequence
< goes on
= timer "Cooking" 600s step=1
> Don't end the sequence yet
= timer "Cooking" 600s step=1
> Don't pause the sequence
= timer "Cooking" 600s step=1
> Don't skip the step
= timer "Cooking" 600s step=1
> Don't go to the next step
= timer "Cooking" 600s step=1

## "then" after the only length: still one timer
> Stell dann einen Timer auf 5 Minuten
= count timer 1
