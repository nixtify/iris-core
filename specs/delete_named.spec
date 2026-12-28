# Offline, a note or an entry of a list is deleted at once only when it was named. What is only similar is asked about with
# its real text, and the yes is for what was there at the question. Reminders: reminder_delete.spec.

# ---- notes ----

## the whole note
> Notiere Milch kaufen
> Notiere Hafermilch testen
> Lösche die Notiz Milch kaufen
< „Milch kaufen“ ist gelöscht
= note "Hafermilch testen"
= count note 1

## the whole note goes before a longer one
> Notiere Milch
> Notiere Milch kaufen
> Lösche die Notiz Milch
< „Milch“ ist gelöscht
= note "Milch kaufen"
= count note 1

## a word of the note is asked about, and goes before a part of a word
> Notiere Milch kaufen
> Notiere Hafermilch testen
> Lösche die Notiz Milch
< Soll ich die Notiz „Milch kaufen“ löschen?
= count note 2
> Ja
< „Milch kaufen“ ist gelöscht
= note "Hafermilch testen"
= count note 1

## a name that is a part of another word
> Notiere Diplomarbeit abgeben
> Lösch die Notiz Oma
< Soll ich die Notiz „Diplomarbeit abgeben“ löschen?
> Nein
= count note 1

## a part of a word is asked about, and yes
> Notiere Hafermilch testen
> Lösche die Notiz Milch
= kind question
< Soll ich die Notiz „Hafermilch testen“ löschen?
= count note 1
> Ja
< „Hafermilch testen“ ist gelöscht
= count note 0

## a part of a word is asked about, and no
> Notiere Hafermilch testen
> Lösche die Notiz Milch
> Nein
< sie bleibt
= count note 1

## another request instead of an answer
> Notiere Hafermilch testen
> Lösche die Notiz Milch
> Notiere Oma anrufen
= note "Oma anrufen"
= count note 2
> Ja
= count note 2

## parts of two notes: which one, and the answer is a part again
> Notiere Hafermilch testen
> Notiere Buttermilch kaufen
> Lösche die Notiz Milch
< Welche Notiz
= count note 2
> Hafer
< Soll ich die Notiz „Hafermilch testen“ löschen?
> Ja
= note "Buttermilch kaufen"
= count note 1

## nothing fits
> Notiere Hafermilch testen
> Lösche die Notiz Steuer
< Welche Notiz
> Steuer
< nicht gefunden
= count note 1

## twice the same note: one of them
> Notiere Milch kaufen
> Notiere Milch kaufen
> Lösche die Notiz Milch kaufen
= count note 1

## en: a part of a word is asked about
@lang en
> Note test the buttermilk
> Delete the note milk
< Should I delete the note “Test the buttermilk”?
= count note 1
> No
< it stays
> Delete the note test the buttermilk
< is deleted
= count note 0

# ---- lists ----

## an entry that is only similar is asked about, and no
@item "Hafermilch" Einkauf
> Lösch die Milch
< Soll ich „Hafermilch“ von der Liste Einkauf löschen?
= count item 1
> Nein
< bleibt
= count item 1

## an entry that is only similar is asked about, and yes
@item "Hafermilch" Einkauf
@item "Brot" Einkauf
> Lösch bitte die Milch von der Einkaufsliste
< Soll ich „Hafermilch“ von der Liste Einkauf löschen?
> Ja
< Hafermilch ist von der Liste gelöscht
= item "Brot"
= count item 1

## another request instead of an answer about an entry
@item "Hafermilch" Einkauf
> Lösch die Milch
> Notiere Oma anrufen
> Ja
= note "Oma anrufen"
= count item 1

## several similar entries: which one
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
< Welchen Eintrag meinst du: Hafermilch und Buttermilch?
= count item 2
> Buttermilch
< Buttermilch ist von der Liste gelöscht
= item "Hafermilch"
= count item 1

## similar only on another list
@item "Hafermilch" Baumarkt
> Lösch die Milch von der Einkaufsliste
< auf keiner Liste gefunden
= count item 1

## a similar entry is left alone where it is not to be deleted
@item "Hafermilch" Einkauf
> Lösch die Milch nicht
> Ja
= count item 1
> Lösch die Milch von der Einkaufsliste nicht
> Ja
= count item 1

## ticking off does not take a similar one
@item "Hafermilch" Einkauf
> Hake die Milch auf der Einkaufsliste ab
= item "Hafermilch" open

## a request for something else is no request to delete an entry
@item "Teebeutel" Einkauf
> Lösche den Timer Tee
= count item 1
> Ja
= count item 1

## the named entry and not the similar one
@item "Hafermilch" Einkauf
@item "Milch" Einkauf
> Lösch die Milch
= item "Hafermilch"
= count item 1

## en: an entry that is only similar is asked about
@lang en
@item "Oat milk" Shopping
@item "Bread" Shopping
> Delete the milk from the shopping list
< Should I delete “Oat milk” from the Shopping list?
= count item 2
> Yes
< is off the list
= item "Bread"
= count item 1

## emptying a list counts what is ticked off, because it goes too
@item "Milch" Einkauf
@item "Brot" Einkauf
> Hake Milch ab
> Leere die Einkaufsliste
< Wirklich alle 2 Einträge auf der Liste Einkauf löschen?
> Ja
< Liste Einkauf ist leer
= count item 0

## which of several lists
@item "Milch" Einkauf
@item "Schrauben" Baumarkt
> Leere die Liste
= kind question
< Welche Liste soll ich leeren?
= count item 2
> Baumarkt
< Wirklich den Eintrag auf der Liste Baumarkt löschen?
> Ja
< Liste Baumarkt ist leer
= item "Milch"
= count item 1

## another request instead of a list
@item "Milch" Einkauf
@item "Schrauben" Baumarkt
> Leere die Liste
> Notiere Oma anrufen
= note "Oma anrufen"
= count item 2

## en: which of several lists
@lang en
@item "Milk" Shopping
@item "Screws" Hardware
> Empty the list
< Which list should I empty?
> The shopping list
< on the Shopping list?
> Yes
= item "Screws"
= count item 1

## an entry that comes between the question and the yes stays
@item "Milch" Einkauf
@item "Brot" Einkauf
> Leere die Einkaufsliste
@item "Eier" Einkauf
> Ja
< Milch und Brot sind von der Liste gelöscht
= item "Eier"
= count item 1

## a list that is only similar: the question has its real name
@item "Milch" Kindergarten
@item "Schrauben" Baumarkt
> Leere die Gartenliste
< Wirklich den Eintrag auf der Liste Kindergarten löschen?
= count item 2
> Nein
= count item 2

## two lists that are similar: which one
@item "Milch" Kindergarten
@item "Schrauben" Obstgarten
> Leere die Gartenliste
< Welche Liste soll ich leeren? Es gibt Kindergarten und Obstgarten.
> Obst
< auf der Liste Obstgarten löschen?
> Ja
= item "Milch"
= count item 1

## "ja" names no list
@item "Milch" Jahresplan
@item "Schrauben" Baumarkt
> Leere die Liste
> Ja
> Ja
= count item 2

## which entry: "Die Hafermilch bleibt" deletes nothing
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Die Hafermilch bleibt
> Ja
= count item 2

## which entry: "Die Hafermilch soll bleiben" deletes nothing
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Die Hafermilch soll bleiben
> Ja
= count item 2

## which entry: "Behalte die Hafermilch" deletes nothing
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Behalte die Hafermilch
> Ja
= count item 2

## which entry: "Lass die Hafermilch drauf" deletes nothing
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Lass die Hafermilch drauf
> Ja
= count item 2

## which entry: "Ohne Hafermilch" deletes nothing
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Ohne Hafermilch
> Ja
= count item 2

## which entry: "Hafermilch ist falsch" deletes nothing
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Hafermilch ist falsch
> Ja
= count item 2

## which entry: "Was ist mit Hafermilch" deletes nothing
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Was ist mit Hafermilch
> Ja
= count item 2

## which entry: "Hafermilch oder Buttermilch" deletes nothing
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Hafermilch oder Buttermilch
> Ja
= count item 2

## which entry: "Nicht die Hafermilch" deletes nothing
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Nicht die Hafermilch
> Ja
= count item 2

## en: which entry: "Keep the oat milk" deletes nothing
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
> Delete the milk from the shopping list
= kind question
> Keep the oat milk
> Yes
= count item 2

## en: which entry: "Anything but oat milk" deletes nothing
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
> Delete the milk from the shopping list
= kind question
> Anything but oat milk
> Yes
= count item 2

## en: which entry: "Oat milk stays" deletes nothing
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
> Delete the milk from the shopping list
= kind question
> Oat milk stays
> Yes
= count item 2

## en: which entry: "Not the oat milk" deletes nothing
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
> Delete the milk from the shopping list
= kind question
> Not the oat milk
> Yes
= count item 2

## which entry: with small words around the name
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Die Hafermilch bitte
< Hafermilch ist von der Liste gelöscht
= item "Buttermilch"
= count item 1

## which entry: both
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch die Milch
> Hafermilch und Buttermilch
< Hafermilch und Buttermilch sind von der Liste gelöscht
= item "Brot"
= count item 1

## which entry: a part of one name is asked about
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Butter
< Soll ich „Buttermilch“ von der Liste Einkauf löschen?
> Ja
= item "Hafermilch"
= count item 1

## which list: "Der Obstgarten bleibt" empties nothing
@item "Milch" Kindergarten
@item "Schrauben" Obstgarten
> Leere die Gartenliste
< Welche Liste
> Der Obstgarten bleibt
> Ja
= count item 2

## which list: "Nicht die Obstgartenliste" empties nothing
@item "Milch" Kindergarten
@item "Schrauben" Obstgarten
> Leere die Gartenliste
< Welche Liste
> Nicht die Obstgartenliste
> Ja
= count item 2

## which list: "Behalte die Obstgartenliste" empties nothing
@item "Milch" Kindergarten
@item "Schrauben" Obstgarten
> Leere die Gartenliste
< Welche Liste
> Behalte die Obstgartenliste
> Ja
= count item 2

## which list: "Alles außer Obstgarten" empties nothing
@item "Milch" Kindergarten
@item "Schrauben" Obstgarten
> Leere die Gartenliste
< Welche Liste
> Alles außer Obstgarten
> Ja
= count item 2

## which list: with the word "list"
@item "Milch" Kindergarten
@item "Schrauben" Obstgarten
> Leere die Gartenliste
> Die Obstgartenliste bitte
< auf der Liste Obstgarten löschen?
> Ja
= item "Milch"
= count item 1

## a sentence for the timers is theirs, whatever is on a list
@item "Timer für Eier" Einkauf
> Stell einen Timer auf 10 Minuten
> Lösch den Timer
= count timer 0
= count item 1

## and so is one for the reminders
@item "Erinnerung an Oma abschicken" Einkauf
> Erinnere mich um 18 Uhr an Oma
> Lösch die Erinnerung
> Ja
= count item 1

## an answer with a list in it puts nothing on that list
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Die Hafermilch bleibt auf der Einkaufsliste
< alles bleibt
> Lösch die Butter
> Die bleibt auf der Einkaufsliste
< bleibt
= count item 2

## several names and more: "Lösch die Buttermilch, die Hafermilch brauchen wir noch" asks which
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Buttermilch, die Hafermilch brauchen wir noch
< Welchen Eintrag meinst du
> Die Buttermilch
= item "Hafermilch"
= count item 1

## several names, and one stays: "Lösch die Buttermilch, die Hafermilch bleibt" deletes the other
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Buttermilch, die Hafermilch bleibt
= item "Hafermilch"
= count item 1

## several names and more: "Lösch die Buttermilch und behalte die Hafermilch" deletes the other
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Buttermilch und behalte die Hafermilch
= item "Hafermilch"
= count item 1

## several names and nothing else go at once
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch bitte Hafermilch, Buttermilch und Brot
= count item 0

## en: several names and more
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
> Delete the buttermilk, the oat milk is still needed
= kind question
= count item 2

## en: several names, and one stays
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
> Delete the buttermilk, the oat milk stays
= item "Oat milk"
= count item 1

## "all timers" is not about the list talked about last
@item "Milch" Einkauf
> Was steht auf der Einkaufsliste?
> Stell einen Timer auf 10 Minuten
> Lösch alle Timer
= count timer 0
> Ja
= count item 1

## nor are "all notes"
@item "Milch" Einkauf
> Was steht auf der Einkaufsliste?
> Lösch alle Notizen
> Ja
= count item 1

## "everything" alone still is
@item "Milch" Einkauf
> Was steht auf der Einkaufsliste?
> Lösch bitte alles
< auf der Liste Einkauf löschen?
> Ja
= count item 0

## en: "all timers"
@lang en
@item "Milk" Shopping
> What is on the shopping list?
> Set a timer for 10 minutes
> Delete all timers
= count timer 0
> Yes
= count item 1

## a sentence for the notes is theirs
@item "Notizbuch" Einkauf
> Notiz: Oma anrufen
> Lösch die Notiz
< Welche Notiz
= count item 1

## a polite sentence asks nothing: "Kannst du Hafermilch und Brot löschen"
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Kannst du Hafermilch und Brot löschen
= item "Buttermilch"
= count item 1

## a polite sentence asks nothing: "Hafermilch und Brot kannst du löschen"
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Hafermilch und Brot kannst du löschen
= item "Buttermilch"
= count item 1

## a polite sentence asks nothing: "Lösch auch Hafermilch und Brot"
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch auch Hafermilch und Brot
= item "Buttermilch"
= count item 1

## a polite sentence asks nothing: "Lösch bitte sofort Hafermilch und Brot"
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch bitte sofort Hafermilch und Brot
= item "Buttermilch"
= count item 1

## en: a polite sentence asks nothing: "Can you delete oat milk and bread"
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
@item "Bread" Shopping
> Can you delete oat milk and bread
= item "Buttermilk"
= count item 1

## en: a polite sentence asks nothing: "Please delete oat milk and bread now"
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
@item "Bread" Shopping
> Please delete oat milk and bread now
= item "Buttermilk"
= count item 1

## which entry: "Beide"
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch die Milch
> Beide
< Hafermilch und Buttermilch sind von der Liste gelöscht
= item "Brot"
= count item 1

## which entry: "Alle beide bitte"
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch die Milch
> Alle beide bitte
< Hafermilch und Buttermilch sind von der Liste gelöscht
= item "Brot"
= count item 1

## which entry: "Alle"
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch die Milch
> Alle
< Hafermilch und Buttermilch sind von der Liste gelöscht
= item "Brot"
= count item 1

## en: which entry: "Both"
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
@item "Bread" Shopping
> Delete the milk from the shopping list
> Both
= item "Bread"
= count item 1

## en: which entry: "Both of them, please"
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
@item "Bread" Shopping
> Delete the milk from the shopping list
> Both of them, please
= item "Bread"
= count item 1

## which entry: not both
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Nicht beide
= count item 2

## which entry: a name and more leaves everything
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Hafermilch oder Buttermilch
< alles bleibt

## which entry: a name and one that is not there
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
> Lösch die Milch
> Hafermilch und Käse
< alles bleibt
= count item 2

## "all ingredients" is about the list
@item "Milch" Einkauf
> Was steht auf der Einkaufsliste?
> Lösch alle Zutaten
< auf der Liste Einkauf löschen?
