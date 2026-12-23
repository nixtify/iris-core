# Alarms. Clock of every case: Tuesday 2026-11-10, 16:00, Europe/Berlin.

## a clock time
> Stell einen Wecker auf 7 Uhr
< 7:00
= alarm 2026-11-11T07:00

## in words
> Weck mich um halb sieben
= alarm 2026-11-11T06:30

## a bare hour is taken as said, not guessed (unlike a reminder)
> Stelle einen Wecker auf fünf
= alarm 2026-11-11T05:00

## later today
> Weck mich um 18 Uhr
= alarm 2026-11-10T18:00

## relative (from the phone log: "Und erstelle einen Wecker in 10 Minuten")
> Erstelle einen Wecker in 10 Minuten
= alarm 2026-11-10T16:10

## tomorrow
> Wecker für morgen um 6:45
= alarm 2026-11-11T06:45

## guided: the time is asked
> Stell einen Wecker
< Wann
= kind question
> um 8 Uhr
= alarm 2026-11-11T08:00

## cancel while asked
> Stell einen Wecker
> Abbrechen
= alarms 0

## the clock app gives no receipt: the reply says so
@alarms unconfirmed
> Stell einen Wecker auf 7 Uhr
< noch nicht bestätigt
= alarm 2026-11-11T07:00

## no clock app: nothing is claimed
@clock missing
> Stell einen Wecker auf 7 Uhr
< keine Uhr-App
= kind failed
= alarms 0

## next alarm
> Stell einen Wecker auf 7 Uhr
> Wann klingelt mein nächster Wecker
< morgen um 7:00 Uhr

## no alarm
> Wann klingelt mein nächster Wecker
< keinen Wecker

## the list opens in the clock app
> Zeig mir meine Wecker
< Weckerliste

## English
@lang en
> Wake me at 6:30
= alarm 2026-11-11T06:30

## "Wecker" inside a reminder is its title (from the phone log)
> Erinnere mich in 10 Minuten daran, den Wecker auszumachen
= alarms 0
= reminder "Wecker ausmachen" 2026-11-10T16:10

## a note about an alarm is a note
> Notiere dass ich einen Wecker stellen muss
= alarms 0
= note "Ich einen Wecker stellen muss"

## the phone reports no alarm: nothing to ask about
> Schalte den Wecker aus
< meldet mir keinen Wecker
= kind failed
= devices 0

## the next alarm is another app's
@next_alarm 2026-11-11T06:30
@next_app other
> Schalte den Wecker aus
< morgen um 6:30 Uhr, aber nicht in deiner Uhr-App
= devices 0

## a timer of Iris is the phone's next alarm: what comes after it, nobody knows
@alarm_hidden yes
> Wann klingelt mein nächster Wecker
< Als Nächstes klingelt ein Timer oder eine Erinnerung von mir. Ob danach ein Wecker gestellt ist, zeigt mir dein Handy solange nicht.
> Schalte den Wecker aus
< zeigt mir dein Handy solange nicht. Ich habe nichts ausgeschaltet.
= kind failed
= devices 0
> Mach den Wecker um 6:45 aus
< den Wecker um 6:45 Uhr auszuschalten?
> Ja
= device dismiss_alarm

## the same while an alarm rings
@alarm_hidden yes
@ringing yes
> Schalte den Wecker aus
< Soll ich den Wecker ausschalten? Falls gerade etwas anderes klingelt, trifft es den nächsten in deiner Uhr-App. Wann der klingelt, weiß ich nicht.
> Ja
= device dismiss_alarm

## the same in English
@lang en
@alarm_hidden yes
> When does my next alarm ring?
< A timer or reminder of mine rings next. Until then your phone does not show me whether an alarm is set after it.
> Turn off my alarm
< I have not turned anything off.
= devices 0

## one rings, and is turned off by hand before the yes
@next_alarm 2026-11-11T07:00
@ringing yes
> Schalte den Wecker aus
< Falls gerade etwas anderes klingelt, trifft es den nächsten: morgen um 7:00 Uhr.
@ringing no
> Ja
< klingelt nichts mehr
= devices 0

## one rings and still does at the yes, English
@lang en
@ringing yes
> Turn off my alarm
< Should I turn off the alarm?
> Yes
< Please check it there
= device dismiss_alarm

# ---- turning one off is not setting one ----
# "Mach den Wecker um 7 aus" set an alarm for 7:00. A yes hands the time to the clock app.

## off: the yes
@next_alarm 2026-11-11T07:00
> Mach den Wecker um 6:45 aus
< 6:45
= kind question
> ja
= device dismiss_alarm
= device "hour":6
= device "minute":45
= alarms 0

## off, English: the yes
@next_alarm 2026-11-11T07:00
@lang en
> Turn off the alarm at 6:45
< 6:45
= kind question
> yes
= device "minute":45
= alarms 0

## off: Mach den Wecker um 7 aus
@next_alarm 2026-11-11T07:00
> Mach den Wecker um 7 aus
< 7:00
= kind question
= alarms 0

## off: Schalte den Wecker um 7 Uhr aus
@next_alarm 2026-11-11T07:00
> Schalte den Wecker um 7 Uhr aus
< 7:00
= kind question
= alarms 0

## off: Stell den Wecker um 7 ab
@next_alarm 2026-11-11T07:00
> Stell den Wecker um 7 ab
< 7:00
= kind question
= alarms 0

## off: Mach den Wecker aus um 7
@next_alarm 2026-11-11T07:00
> Mach den Wecker aus um 7
< 7:00
= kind question
= alarms 0

## off: Stell den Wecker ab um 7
@next_alarm 2026-11-11T07:00
> Stell den Wecker ab um 7
< 7:00
= kind question
= alarms 0

## off: Mach den Wecker für 7 Uhr aus
@next_alarm 2026-11-11T07:00
> Mach den Wecker für 7 Uhr aus
< 7:00
= kind question
= alarms 0

## off: Mach den 7 Uhr Wecker aus
@next_alarm 2026-11-11T07:00
> Mach den 7 Uhr Wecker aus
< 7:00
= kind question
= alarms 0

## off: Mach den 7-Uhr-Wecker aus
@next_alarm 2026-11-11T07:00
> Mach den 7-Uhr-Wecker aus
< 7:00
= kind question
= alarms 0

## off: Schalte den Wecker morgen um 7 aus
@next_alarm 2026-11-11T07:00
> Schalte den Wecker morgen um 7 aus
< 7:00
= kind question
= alarms 0

## off: Wecker 7 Uhr aus
@next_alarm 2026-11-11T07:00
> Wecker 7 Uhr aus
< 7:00
= kind question
= alarms 0

## off: Wecker um 7 ausschalten
@next_alarm 2026-11-11T07:00
> Wecker um 7 ausschalten
< 7:00
= kind question
= alarms 0

## off: Lösch den Wecker um 7
@next_alarm 2026-11-11T07:00
> Lösch den Wecker um 7
< 7:00
= kind question
= alarms 0

## off: Deaktiviere den Wecker um sieben
@next_alarm 2026-11-11T07:00
> Deaktiviere den Wecker um sieben
< 7:00
= kind question
= alarms 0

## off: Brich den Wecker um 7 ab
@next_alarm 2026-11-11T07:00
> Brich den Wecker um 7 ab
< 7:00
= kind question
= alarms 0

## off: Kannst du den Wecker um 7 bitte ausmachen?
@next_alarm 2026-11-11T07:00
> Kannst du den Wecker um 7 bitte ausmachen?
< 7:00
= kind question
= alarms 0

## off: Ich brauche den Wecker um 7 nicht mehr
@next_alarm 2026-11-11T07:00
> Ich brauche den Wecker um 7 nicht mehr
< 7:00
= kind question
= alarms 0

## off: Kein Wecker um 7
@next_alarm 2026-11-11T07:00
> Kein Wecker um 7
< 7:00
= kind question
= alarms 0

## off: Turn off the alarm at 7
@next_alarm 2026-11-11T07:00
@lang en
> Turn off the alarm at 7
< 7:00
= kind question
= alarms 0

## off: Turn the alarm at 7 off
@next_alarm 2026-11-11T07:00
@lang en
> Turn the alarm at 7 off
< 7:00
= kind question
= alarms 0

## off: Turn my 7 am alarm off
@next_alarm 2026-11-11T07:00
@lang en
> Turn my 7 am alarm off
< 7:00
= kind question
= alarms 0

## off: Turn off my 7 am alarm
@next_alarm 2026-11-11T07:00
@lang en
> Turn off my 7 am alarm
< 7:00
= kind question
= alarms 0

## off: Switch off the alarm at 7
@next_alarm 2026-11-11T07:00
@lang en
> Switch off the alarm at 7
< 7:00
= kind question
= alarms 0

## off: Cancel the alarm at 7
@next_alarm 2026-11-11T07:00
@lang en
> Cancel the alarm at 7
< 7:00
= kind question
= alarms 0

## off: Delete the alarm for 7 am
@next_alarm 2026-11-11T07:00
@lang en
> Delete the alarm for 7 am
< 7:00
= kind question
= alarms 0

## off: Remove the 7 am alarm
@next_alarm 2026-11-11T07:00
@lang en
> Remove the 7 am alarm
< 7:00
= kind question
= alarms 0

## off: Stop the alarm at 7
@next_alarm 2026-11-11T07:00
@lang en
> Stop the alarm at 7
< 7:00
= kind question
= alarms 0

## off: Alarm at 7 off
@next_alarm 2026-11-11T07:00
@lang en
> Alarm at 7 off
< 7:00
= kind question
= alarms 0

## off: Alarm 7 am off
@next_alarm 2026-11-11T07:00
@lang en
> Alarm 7 am off
< 7:00
= kind question
= alarms 0

## off: I don't need the alarm at 7 anymore
@next_alarm 2026-11-11T07:00
@lang en
> I don't need the alarm at 7 anymore
< 7:00
= kind question
= alarms 0

## off without a clock time: the next one is meant
@next_alarm 2026-11-11T07:00
> Schalte den Wecker morgen aus
< nächsten Wecker
= kind question
= alarms 0

## off without a clock time, English
@next_alarm 2026-11-11T07:00
@lang en
> Turn the alarm off
< next alarm
= kind question
= alarms 0

# ---- and setting one stays setting one ----

## on: Wecker um 7
> Wecker um 7
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: Mach den Wecker um 7
> Mach den Wecker um 7
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: Mach mir einen Wecker um 7 an
> Mach mir einen Wecker um 7 an
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: Schalte den Wecker um 7 ein
> Schalte den Wecker um 7 ein
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: Stell den Wecker um 7
> Stell den Wecker um 7
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: Stell den Wecker ab morgen um 7
> Stell den Wecker ab morgen um 7
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: Stell den Wecker um 7 und mach das Licht aus
> Stell den Wecker um 7 und mach das Licht aus
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: Stell den Wecker um 7 ich muss früh aus dem Haus
> Stell den Wecker um 7 ich muss früh aus dem Haus
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: every day from 7
> Stell den Wecker täglich ab 7 Uhr
= alarm 2026-11-11T07:00 days=1,2,3,4,5,6,7
= devices 0

## on: Alarm at 7
@lang en
> Alarm at 7
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: Set the alarm for 7 am
@lang en
> Set the alarm for 7 am
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: Turn on the alarm at 7
@lang en
> Turn on the alarm at 7
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: Turn the alarm at 7 on
@lang en
> Turn the alarm at 7 on
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

## on: Set an alarm for 7 and turn off the light
@lang en
> Set an alarm for 7 and turn off the light
= alarm 2026-11-11T07:00
= alarms 1
= devices 0

# ---- "not off" neither sets nor turns off ----

## leave: Mach den Wecker um 7 nicht aus
> Mach den Wecker um 7 nicht aus
< nichts geändert
= kind done
= alarms 0
= devices 0

## leave: Schalte den Wecker nicht aus
> Schalte den Wecker nicht aus
< nichts geändert
= kind done
= alarms 0
= devices 0

## leave: Mach nicht den Wecker um 7 aus
> Mach nicht den Wecker um 7 aus
< nichts geändert
= kind done
= alarms 0
= devices 0

## leave: Lösch den Wecker um 7 nicht
> Lösch den Wecker um 7 nicht
< nichts geändert
= kind done
= alarms 0
= devices 0

## leave: Stell den Wecker um 7 nicht ab
> Stell den Wecker um 7 nicht ab
< nichts geändert
= kind done
= alarms 0
= devices 0

## leave: Stell keinen Wecker um 7
> Stell keinen Wecker um 7
< nichts geändert
= kind done
= alarms 0
= devices 0

## leave: Weck mich nicht um 7
> Weck mich nicht um 7
< nichts geändert
= kind done
= alarms 0
= devices 0

## leave: Don't turn off the alarm at 7
@lang en
> Don't turn off the alarm at 7
< not changed
= kind done
= alarms 0
= devices 0

## leave: Do not turn the alarm at 7 off
@lang en
> Do not turn the alarm at 7 off
< not changed
= kind done
= alarms 0
= devices 0

## leave: Don't turn off the alarm
@lang en
> Don't turn off the alarm
< not changed
= kind done
= alarms 0
= devices 0

## leave: Don't delete the alarm at 7
@lang en
> Don't delete the alarm at 7
< not changed
= kind done
= alarms 0
= devices 0

## leave: Don't set an alarm for 7
@lang en
> Don't set an alarm for 7
< not changed
= kind done
= alarms 0
= devices 0

## leave: Don't wake me at 7
@lang en
> Don't wake me at 7
< not changed
= kind done
= alarms 0
= devices 0

## a "not" that is not about the alarm still sets it
> Stell den Wecker um 7 damit ich nicht verschlafe
= alarm 2026-11-11T07:00

## a "not" that is not about the alarm, English
@lang en
> Set an alarm for 7 so I don't oversleep
= alarm 2026-11-11T07:00

## "don't forget to set one" sets one
@lang en
> Don't forget to set an alarm for 7
= alarm 2026-11-11T07:00

# ---- "not at 7 but at 8": never the time that was ruled out, so it asks ----

## not this time: Stell den Wecker nicht auf 7 sondern auf 8
> Stell den Wecker nicht auf 7 sondern auf 8
= kind question
= alarms 0
> um 8
= alarm 2026-11-11T08:00

## not this time: Stell den Wecker morgen nicht um 7, sondern um 8 Uhr
> Stell den Wecker morgen nicht um 7, sondern um 8 Uhr
= kind question
= alarms 0
> um 8
= alarm 2026-11-11T08:00

## not this time: Weck mich nicht um sieben sondern um acht
> Weck mich nicht um sieben sondern um acht
= kind question
= alarms 0
> um 8
= alarm 2026-11-11T08:00

## not this time: Don't set the alarm for 7 but for 8
@lang en
> Don't set the alarm for 7 but for 8
= kind question
= alarms 0
> at 8
= alarm 2026-11-11T08:00

## not this time: Set the alarm not for 7 but for 8
@lang en
> Set the alarm not for 7 but for 8
= kind question
= alarms 0
> at 8
= alarm 2026-11-11T08:00

## not this time: Don't wake me at 7 but at 8
@lang en
> Don't wake me at 7 but at 8
= kind question
= alarms 0
> at 8
= alarm 2026-11-11T08:00

## not this one: Mach den Wecker nicht um 7 aus sondern um 8
> Mach den Wecker nicht um 7 aus sondern um 8
= alarms 0
= devices 0

## not this one: Don't turn off the alarm at 7 but the one at 8
@lang en
> Don't turn off the alarm at 7 but the one at 8
= alarms 0
= devices 0

## still sets: Stell den Wecker auf 8 und nicht auf 7
> Stell den Wecker auf 8 und nicht auf 7
= alarm 2026-11-11T08:00

## still sets: Stell den Wecker um 7, nicht weil ich muss, sondern weil ich will
> Stell den Wecker um 7, nicht weil ich muss, sondern weil ich will
= alarm 2026-11-11T07:00

## still sets: Stell den Wecker nicht nur morgen um 7 sondern auch übermorgen
> Stell den Wecker nicht nur morgen um 7 sondern auch übermorgen
= alarm 2026-11-11T07:00

## still sets: Set the alarm for 8, not 7
@lang en
> Set the alarm for 8, not 7
= alarm 2026-11-11T08:00

## still sets: Don't forget to set an alarm for 7 but keep it quiet
@lang en
> Don't forget to set an alarm for 7 but keep it quiet
= alarm 2026-11-11T07:00

# ---- rules that had no case (review of #50) ----

## off, only a day: the word in front of it belongs to it
@next_alarm 2026-11-16T07:00
> Schalte den Wecker ab Montag aus
= kind question
= alarms 0

## off, only a day, English
@lang en
@next_alarm 2026-11-16T07:00
> Cancel the alarm for monday
= kind question
= alarms 0

## still sets: Weck mich um 6 nicht um 7 sondern um 6
> Weck mich um 6 nicht um 7 sondern um 6
= alarm 2026-11-11T06:00
