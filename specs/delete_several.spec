# "Lösch Milch und Brot von der Einkaufsliste": the end of the sentence is no request to add bread

## Lösch Hafermilch, Buttermilch und Brot von der Einkaufsliste
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch Hafermilch, Buttermilch und Brot von der Einkaufsliste
< Hafermilch, Buttermilch und Brot sind von der Liste gelöscht
= count item 0

## Streich Hafermilch, Buttermilch und Brot von meiner Liste
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Streich Hafermilch, Buttermilch und Brot von meiner Liste
< Hafermilch, Buttermilch und Brot sind von der Liste gelöscht
= count item 0

## Entferne die Hafermilch und das Brot vom Einkaufszettel
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Entferne die Hafermilch und das Brot vom Einkaufszettel
= item "Buttermilch"
= count item 1

## Lösch Hafermilch und Brot aus der Einkaufsliste
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch Hafermilch und Brot aus der Einkaufsliste
= item "Buttermilch"
= count item 1

## Lösch Hafermilch und Brot auf der Einkaufsliste
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch Hafermilch und Brot auf der Einkaufsliste
= item "Buttermilch"
= count item 1

## Lösch Hafermilch und Käse von der Einkaufsliste
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch Hafermilch und Käse von der Einkaufsliste
= item "Buttermilch"
= item "Brot"
= count item 2

## Lösch Hafermilch und Brot von der Einkaufsliste und stell einen Timer auf 5 Minuten
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch Hafermilch und Brot von der Einkaufsliste und stell einen Timer auf 5 Minuten
= item "Buttermilch"
= count item 1
= count timer 1

## Lösch Hafermilch und setz Käse auf die Einkaufsliste
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch Hafermilch und setz Käse auf die Einkaufsliste
= item "Buttermilch"
= item "Brot"
= item "Käse"
= count item 3

## Lösch Hafermilch und Käse auf die Einkaufsliste
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Lösch Hafermilch und Käse auf die Einkaufsliste
= item "Buttermilch"
= item "Brot"
= item "Käse"
= count item 3

## Stell einen Timer auf 5 Minuten und Käse auf der Einkaufsliste
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Stell einen Timer auf 5 Minuten und Käse auf der Einkaufsliste
= item "Hafermilch"
= item "Buttermilch"
= item "Brot"
= item "Käse"
= count item 4
= count timer 1

## Brot von der Einkaufsliste
@item "Hafermilch" Einkauf
@item "Buttermilch" Einkauf
@item "Brot" Einkauf
> Brot von der Einkaufsliste
< Soll ich „Brot“ von der Liste Einkauf löschen?
= item "Hafermilch"
= item "Buttermilch"
= item "Brot"
= count item 3
> Ja
= count item 2

## Delete oat milk, buttermilk and bread from the shopping list
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
@item "Bread" Shopping
> Delete oat milk, buttermilk and bread from the shopping list
< Oat milk, Buttermilk and Bread are off the list
= count item 0

## Take oat milk and bread off the shopping list
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
@item "Bread" Shopping
> Take oat milk and bread off the shopping list
= item "Buttermilk"
= count item 1

## Remove the oat milk and the bread from my shopping list
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
@item "Bread" Shopping
> Remove the oat milk and the bread from my shopping list
= item "Buttermilk"
= count item 1

## Delete oat milk and bread on the shopping list
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
@item "Bread" Shopping
> Delete oat milk and bread on the shopping list
= item "Buttermilk"
= count item 1

## Delete oat milk and add cheese to the shopping list
@lang en
@item "Oat milk" Shopping
@item "Buttermilk" Shopping
@item "Bread" Shopping
> Delete oat milk and add cheese to the shopping list
= item "Buttermilk"
= item "Bread"
= item "Cheese"
= count item 3

## Cross off oat milk and bread on the shopping list
@lang en
@item "Oat milk" Shopping
@item "Bread" Shopping
> Cross off oat milk and bread on the shopping list
< Oat milk and Bread are ticked off
= count item 0

# what stands behind "und" is a request of its own when the first one is whole, belongs to another skill or the second has a verb

## Lösch den Timer und Milch von der Einkaufsliste
@item "Milch" Einkauf
> Stell einen Timer auf 5 Minuten
> Lösch den Timer und Milch von der Einkaufsliste
< Soll ich „Milch“
= count timer 0

## Lösch Milch und notiere Käse auf der Einkaufsliste
@item "Milch" Einkauf
> Lösch Milch und notiere Käse auf der Einkaufsliste
= item "Käse"
= count item 1

## Lösch Milch und ergänze Käse auf der Einkaufsliste
@item "Milch" Einkauf
@item "Brot" Einkauf
> Lösch Milch und ergänze Käse auf der Einkaufsliste
= item "Brot"
= count item 2

## Lösch Milch von der Einkaufsliste und Hemd auf der Packliste
@item "Milch" Einkauf
> Lösch Milch von der Einkaufsliste und Hemd auf der Packliste
= item "Hemd"
= count item 1

## Setz Käse auf die Einkaufsliste und Hemd auf der Packliste
> Setz Käse auf die Einkaufsliste und Hemd auf der Packliste
< Käse steht auf der Liste Einkauf. Hemd steht auf der Liste Pack.
= count item 2

## Lösch Milch von der Einkaufsliste und Hemd von der Packliste
@item "Milch" Einkauf
@item "Hemd" Pack
> Lösch Milch von der Einkaufsliste und Hemd von der Packliste
< Soll ich „Hemd“
= item "Hemd"
= count item 1

## Hak Hafermilch und das Brot auf der Einkaufsliste ab
@item "Hafermilch" Einkauf
@item "Brot" Einkauf
> Hak Hafermilch und das Brot auf der Einkaufsliste ab
= count item 0

## Delete milk and note cheese on the shopping list
@lang en
@item "Milk" Shopping
> Delete milk and note cheese on the shopping list
= item "Cheese"
= count item 1

## Delete the timer and milk from the shopping list
@lang en
@item "Milk" Shopping
> Set a timer for 5 minutes
> Delete the timer and milk from the shopping list
< Should I
= count timer 0
