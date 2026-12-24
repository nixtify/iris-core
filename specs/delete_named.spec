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
