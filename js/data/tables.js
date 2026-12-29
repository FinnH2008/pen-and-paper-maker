// Zufallstabellen für Spielleitung und Spieler. Eine Zeile = ein Eintrag (Name, Ort, Begegnung ...).
// Syntax (siehe core/tables.js):
//   3x Text        dreifache Wahrscheinlichkeit
//   {Name}         würfelt auf einer anderen Tabelle (Groß-/Kleinschreibung egal)
//   {2d6}          würfelt direkt
//   [a|b|c]        eine der Möglichkeiten
// Die Gruppe gibt das Genre an: Fantasy, Horror, Sci-Fi oder Modern.
export const TABLES = [
  // ---------- Fantasy ----------
  { id: 'fantasy-vornamen', name: 'Fantasy-Vornamen', group: 'Fantasy', entries: `
Aldric
Brienne
Corvin
Dagna
Elowen
Fenris
Gisela
Hadrun
Ilvane
Jorrin
Kessa
Lorin
Mirabel
Naevin
Ottokar
Perrin
Quirin
Runa
Silvan
Thessa
Ulvar
Vesna
Wendel
3x Yrsa` },
  { id: 'fantasy-nachnamen', name: 'Fantasy-Nachnamen', group: 'Fantasy', entries: `
Aschenfeld
Brandstetter
Dornwald
Eisenhorn
Falkenrast
Graufurt
Hohlbach
Jägerstein
Kupferhain
Lindenfels
Moosgrund
Nebelhorst
Ravensbrück
Schwarzbach
Tannhaus
Wolkenfeld
Zinnhagen
Mühlenbrand
3x Rotklinge` },
  { id: 'fantasy-schenkennamen', name: 'Fantasy-Schenkennamen', group: 'Fantasy', entries: `
Zum Lahmen Esel
Der Gebrochene Krug
Zur Eisernen Gans
Das Schlafende Schwein
Zum Silbernen Mond
Die Rote Laterne
Zum Schiefen Turm
Der Frohe Dachs
Zur Blinden Kerze
Das Goldene Fass
Zum Krummen Anker
Die Trunkene Harfe
Zum Ruhenden Drachen
Der Hungrige Wolf
Zur Letzten Hoffnung
Das Knarrende Rad
3x {Fantasy-Vornamen}s Schenke` },
  { id: 'fantasy-ortsnamen', name: 'Fantasy-Ortsnamen', group: 'Fantasy', entries: `
Dornhagen
Eisfurt
Krähenmoor
Mirenbruck
Sankt Harrow
Hügelrast
Kieselbach
Lichtung am Stein
Grünhollow
Weißberg
Rabenhorst
Sumpfwiese
Brunnenhof
Ascheborn
Tiefenbrunn
Hohlstein
3x {Fantasy-Nachnamen}-Hof` },
  { id: 'fantasy-ruinen', name: 'Fantasy-Ruinen', group: 'Fantasy', entries: `
Ein eingestürzter Wachturm, dessen Treppe ins Leere führt
Eine Zisterne voller Knochen und klarem Wasser
Ein Tempel, dessen Altar noch warm ist
Eine Brücke, die nur bei Vollmond begehbar ist
Ein Keller mit einer versiegelten Tür aus Bronze
Ein Friedhof mit Gräbern, die sich über Nacht öffnen
Ein Kloster, aus dem der Gesang nie verstummt
Eine Mühle, deren Rad sich gegen den Wind dreht
Eine Burg, die auf den Karten nicht existiert
Ein Brunnen, in dem ein Auge schwimmt
Ein Bergfried mit einem Fenster ohne Glas
Ein Steinkreis mit drei fehlenden Steinen
3x Eine Hütte mit frischem Brot auf dem Tisch
Ein Gewölbe mit Spuren von Krallen an der Decke
Ein Turm, dessen Glocke von allein läutet
Eine Stadtmauer, in die ein Name eingemeißelt ist, den niemand kennt` },
  { id: 'fantasy-waldorte', name: 'Fantasy-Waldorte', group: 'Fantasy', entries: `
Eine Lichtung mit einem uralten Eichenthron
Ein Bach, der bergauf fließt
Ein hohler Baum, in dem jemand schläft
Ein Moor mit Irrlichtern über dem Wasser
Ein Pilzring, der keinen Schatten wirft
Eine Felsschlucht mit vielen Echos
Ein Hain mit weißen Birken, die flüstern
Eine Hütte am Waldrand, halb im Boden versunken
Ein Dornengestrüpp, das einen Weg freigibt
Ein Teich, so still wie ein Spiegel
Ein Wegkreuz mit drei Richtungen und keiner Inschrift
Eine Quelle, aus der Honig fließt
3x Ein dichter Nadelwald ohne Vogelgesang
Ein Steinbogen, der zu einer anderen Jahreszeit führt
Eine Wildfährte, die in eine Mauer mündet
Ein Haselstrauch mit Schlüsseln statt Früchten` },
  { id: 'fantasy-beute', name: 'Fantasy-Beute', group: 'Fantasy', entries: `
Ein Beutel mit {2d6} Silbermünzen und einem Fischgräten-Amulett
Ein Dolch mit einem Griff aus Knochen
Ein Kettenhemd, das nach Rosen riecht
Ein Schild mit dem Wappen eines verschwundenen Hauses
Eine Schriftrolle mit einer Karte, deren Ende fehlt
Ein Ring, der beim Anlegen leise summt
{Fantasy-Zauberdinge}
Eine Laterne mit Glas aus blauem Eis
Ein Stiefelpaar, das Schritte lauter macht
Ein Helm mit einer eingebeulten Feder
Ein Trinkhorn mit eingeritzten Namen
3x Ein Sack mit {1d6} Silberbarren
Eine Brosche aus Bernstein mit einer Mücke darin
Ein Wurfmesser mit verbogener Spitze
Eine Lederkappe, die immer trocken bleibt
Ein Buch mit leeren Seiten, die sich füllen, sobald man sie liest` },
  { id: 'fantasy-zauberdinge', name: 'Fantasy-Zauberdinge', group: 'Fantasy', entries: `
Ein Kristall, der bei Lüge trübe wird
Ein Trank, der für eine Stunde Tiere verstehen lässt
Ein Stab, der leise nach Osten zeigt
Eine Kerze, die nur im Dunkeln brennt
Ein Amulett, das vor Gift schützt, aber nicht vor Gedanken
Ein Zauberspruch auf Pergament, halb verbrannt
Eine Münze, die immer auf dem Rand landet
Eine Maske, die die Stimme des Trägers verändert
Ein Phiole mit Nebel, der Wünsche erfüllt, wenn man ihn ausatmet
Ein Armband mit drei leeren Fassungen
Ein Knochenwürfel, der stets die höchste Zahl zeigt, wenn man lügt
3x Ein Trank der Heilung, bitter wie Galle
Eine Rune aus Obsidian, warm bei Gefahr
Ein Spiegel, der eine andere Stadt zeigt
Ein Federkiel, der Tinte aus Blut schreibt
Eine Glocke, deren Klang Mauern zum Zittern bringt` },
  { id: 'fantasy-wetter', name: 'Fantasy-Wetter', group: 'Fantasy', entries: `
Ein klarer Himmel, aber ein Donnern aus der Ferne
Dichter Nebel, in dem man kaum die eigene Hand sieht
Ein warmer Frühlingsregen, der nach Kräutern riecht
3x Ein trockener Wind, der Staub über die Straße treibt
Schnee, der in der Luft zu schweben scheint
Ein Sturm mit Hagel so groß wie Murmeln
Eine Hitze, die das Pflaster zum Schmelzen bringt
Ein Sternenhimmel mit einer grünen Sternschnuppe
Ein Morgen, an dem jeder Tau in Farbe leuchtet
Dunkle Wolken, die sich in einer Spirale drehen
Ein Regenbogen, der an einem Hügel endet
Ein Schneesturm, der plötzlich von einer Sekunde auf die andere abbricht
Eine Mondfinsternis, die drei Tage dauert
Heftiger Wind, der Glockenklang über das Land trägt
Eine Stille, in der selbst die Flüsse nicht rauschen` },
  { id: 'fantasy-begegnungen-wald', name: 'Fantasy-Begegnungen-Wald', group: 'Fantasy', entries: `
Ein Rudel Wölfe, das in gebührendem Abstand folgt
Ein Holzfäller, der sich verirrt hat und Hilfe sucht
Ein Irrlicht, das einen falschen Pfad zeigt
Eine Gruppe Räuber, die einen Wegezoll verlangt
3x Ein Einsiedler, der Pilze sammelt und reden will
Eine verletzte Hirschkuh mit einem Pfeil im Hals
Ein Druide, der die Fragen der Gruppe mit Gegenfragen beantwortet
Ein Bär, der einen Honigtopf bewacht
Eine Spinne von der Größe eines Karrens
Ein Bote, der eine Nachricht für jemand anderen trägt
Eine Jagdgesellschaft, die die Gruppe für Wild hält
Ein Waldgeist, der einen Gegenstand gegen ein Geheimnis tauscht
Ein Lager mit noch warmer Glut und niemandem daneben
Ein Kind, das allein durch den Wald wandert und behauptet, es habe sich verirrt
Eine Elfenjagd, bei der die Beute um Hilfe bittet
Ein Schwarm Raben, der einer Person folgt` },
  { id: 'fantasy-begegnungen-strasse', name: 'Fantasy-Begegnungen-Straße', group: 'Fantasy', entries: `
Ein Händlerzug mit Wagen voller {Fantasy-Beute}
Ein Wegelagerer, der mit einem Lächeln grüßt
Eine Pilgergruppe, die ein Gebet für Reisende spricht
Ein Söldner, der Arbeit sucht und nicht wählerisch ist
3x Ein Bettler, der mehr weiß, als er sagen sollte
Eine Kutsche mit zerbrochenem Rad und einem Adligen darin
Ein Bote in Eile, der sein Pferd verloren hat
Ein Fahrender Sänger, der die Geschichte der Gruppe erzählen will
Eine Wache, die einen Steckbrief überprüft
Ein Zwerg mit einem Esel, der sich weigert weiterzugehen
Eine Herde Schafe, die den Weg blockiert
Ein Heiler, der für seine Dienste Geschichten verlangt
Eine Frau mit verbundenen Augen, die den Weg sicher kennt
Ein Kaufmann, der seine Waren als magisch anpreist
Ein Pferd, das die Gruppe anhält und nicht weitergehen lässt
Eine Schar Gänse, die einen Hund verjagt, der auf den Wagen springt` },
  { id: 'fantasy-npc-eigenheiten', name: 'Fantasy-NPC-Eigenheiten', group: 'Fantasy', entries: `
Spricht nur in Sprichwörtern aus der Heimat
Trägt immer Handschuhe, auch beim Essen
Zählt beim Reden die Finger ab
Hat Angst vor Pferden, aber reitet gern
Sammelt Knöpfe von jedem Fremden
Lacht laut, wenn jemand von Toten spricht
Hat einen Papagei, der Geheimnisse verrät
Summt beim Nachdenken eine traurige Melodie
Kann sich keine Gesichter merken, nur Schuhe
Trinkt nur Wasser aus einer bestimmten Schale
Wäscht sich ständig die Hände
Redet mit einer Ratte auf der Schulter
Bietet jedem einen Keks an, egal wie die Lage ist
Besteht darauf, dass alle ihre Namen richtig aussprechen
Hat eine Narbe, die sie als Glücksbringer bezeichnet
Hält jede Verhandlung für ein Turnier
Fürchtet Spiegel und verhängt alle Fenster` },
  { id: 'fantasy-geruechte', name: 'Fantasy-Gerüchte', group: 'Fantasy', entries: `
Im Wald um {Fantasy-Ortsnamen} sind wieder Wolfsspuren aufgetaucht, die auf zwei Beinen laufen
Der König soll einen Schatz versteckt haben, den nur ein Bettler kennt
Ein Bruder des Schmieds wurde vom Mond gefangen und kehrte mit fremden Augen zurück
Drei Fischer haben in der Nacht ein Licht unter dem Wasser gesehen
Die Mönche von {Fantasy-Ruinen} verkaufen Staub, der Tote weckt
Ein Zauberer soll zwanzig Jahre in einem Baum gewohnt haben
Der Wirt im {Fantasy-Schenkennamen} schuldet jemandem sein Herz
Ein Drache schläft angeblich unter dem Marktplatz von {Fantasy-Ortsnamen}
Wer am Brunnen dreimal den eigenen Namen ruft, hört eine Antwort
Die Grafentochter ist in Wahrheit ein Verwandelter aus dem Feenreich
Ein Ritter ist zurückgekehrt, doch sein Schwert ist aus Glas
Die Ernte fällt aus, weil Krähen den Samen beim Keimen singen hören
3x Man sagt, die Stadtwache bestecht sich mit Eiern
Ein Söldner hat einen Pakt mit einem Geist geschlossen und zahlt ihn mit Zeit
Hinter der Kirche von {Fantasy-Ortsnamen} wächst eine Blume, die Wünsche frisst
Der alte Förster soll Briefe von Toten beantworten` },
  { id: 'fantasy-aufhaenger', name: 'Fantasy-Aufhänger', group: 'Fantasy', entries: `
Ein Bote bittet um Hilfe, doch sein Siegel ist gefälscht
Ein Schatz liegt in {Fantasy-Ruinen}, aber ein Wächter will ihn nicht hergeben
Ein Dorf in {Fantasy-Ortsnamen} verschwindet über Nacht, und nur ein Kind erinnert sich
Die Gruppe soll einen Gegenstand aus {Fantasy-Beute} zurückbringen, bevor der Besitzer merkt, dass er fehlt
Ein Magier bietet Gold für eine Haarlocke aus einem heiligen Hain
{Fantasy-NPC-Eigenheiten} sucht Verbündete für eine gefährliche Reise
Eine Fehde zwischen zwei Familien eskaliert auf dem Markt
Ein Gefangener in {Fantasy-Ortsnamen} behauptet, der König sei tot
Eine Karte zeigt einen Weg durch {Fantasy-Waldorte}, der nicht existieren dürfte
Ein Pilger bittet die Gruppe, eine Glocke zu läuten, die seit Jahren schweigt
Ein Dieb hat den Ring eines Priesters gestohlen und ist plötzlich verschwunden
Ein Dämon hat einen Vertrag angeboten, dessen Bedingungen niemand kennt
Eine Ernte verdorrt, und der Bauer beschuldigt eine Hexe
Ein Turnier verlangt einen Ritter aus der Gruppe, der nie gesehen wurde
Eine Totenmesse wird gestört, und die Verstorbenen sind wütend
Die Gruppe wird zum Essen in ein Schloss eingeladen, wo jeder Gast verschwunden ist` },
  { id: 'fantasy-wendungen', name: 'Fantasy-Wendungen', group: 'Fantasy', entries: `
Der Bote ist ein Doppelgänger des Königs
Die Karte stammt vom Feind und führt in eine Falle
Der Schatz gehörte einst dem Bösewicht, der nun als Bettler lebt
Der Wirt ist ein Drache in Menschengestalt
Das Siegel ist echt, aber der Absender ist tot
Der Freund aus der Heimat ist ein Gestaltwandler
Die Wache hat die Gruppe bereits verkauft
Die Ruine ist kein Ort, sondern ein Gefängnis für einen Geist
Der Fluch wirkt auch rückwärts: Wer hilft, wird selbst verflucht
Der verschollene Held hat sich selbst versteinert
Ein Verbündeter hat seine Erinnerung gegen Macht eingetauscht
Die Burg steht auf dem Rücken eines schlafenden Riesen
3x Nichts ist, wie es scheint, aber das Gegenteil stimmt auch nicht
Der Mönch, der den Segen spricht, ist der Gesuchte
Das Ritual kann nur gelingen, wenn ein Gruppenmitglied freiwillig stirbt
Die Stimme aus dem Brunnen gehört dem eigenen Anführer` },

  // ---------- Horror ----------
  { id: 'horror-namen', name: 'Horror-Namen', group: 'Horror', entries: `
Agathe Lenz
Konrad Fehr
Mathilde Ruhm
Johannes Brenner
Else Wenzel
Anton Kessler
Hedwig Maler
Friedrich Stein
Berta Hollmann
Oskar Vogt
Rosalie Dorn
Ludwig Kahle
Magdalena Thorn
Emil Schnell
Gertrud Feld
Walther Moor
3x Ida Stille` },
  { id: 'horror-orte', name: 'Horror-Orte', group: 'Horror', entries: `
Eine verlassene Mühle, deren Rad noch knarrt
Ein Krankenhausflügel, dessen Betten frisch bezogen sind
Ein Gutshof mit geöffneten Fenstern im Winter
Ein Kinderheim mit einem Spielzimmer, das zu groß ist
Eine Kapelle, in der die Kerzen niemals ausgehen
Ein Keller unter dem Bahnhof, zu dem keine Treppe führt
Ein Dorf, dessen Bewohner alle den gleichen Traum haben
Ein Moorhaus, dessen Fenster zum Wasser zeigen
Eine Schule, in der die Uhr rückwärts läuft
Ein Hotel am See, das im Winter geöffnet ist
3x Eine Waldhütte mit Puppen auf der Veranda
Eine Gruft mit Briefen an die Lebenden
Ein Leuchtturm, dessen Lichter nur Schiffe ohne Namen sehen
Ein Haus mit einem Brunnen im Keller, der immer voll ist
Ein Bauernhof, auf dem die Tiere schweigen
Ein Friedhof, auf dessen Grabsteinen das eigene Datum steht` },
  { id: 'horror-funde', name: 'Horror-Funde', group: 'Horror', entries: `
Ein Tagebuch, dessen letzte Seite mit der eigenen Handschrift geschrieben ist
Eine Fotografie, auf der eine Person fehlt
Ein Brief mit einer Frist: heute um Mitternacht
Eine Puppe mit frischen Schmutzspuren an den Füßen
Ein Schlüssel mit einem Namensschild eines Gefangenen
Eine Taschenlampe, die noch warm ist
Ein Kompass, dessen Nadel auf den Keller zeigt
Ein Zahnspange aus Eisen, zu klein für einen Erwachsenen
Ein Tonband mit dem eigenen Flüstern
Ein Stück Kreide mit einer Kinderzeichnung von der Gruppe
Ein Gebetbuch mit herausgeschnittenen Gebeten
Eine Glasphiole mit Erde aus einem nicht existierenden Friedhof
3x Ein Revolver mit einer Patrone weniger als gezählt
Ein Schreibheft, in dem Namen durchgestrichen sind
Ein Messer mit einem Griff aus Knochen und einer Gravur mit Datum
Eine Brille, durch die man die Schatten sehen kann` },
  { id: 'horror-wetter', name: 'Horror-Wetter', group: 'Horror', entries: `
Ein Nebel, der nach Friedhof riecht
Ein Regen, der auf dem Dach klopft, obwohl kein Wind geht
Eine Stille, bei der jede Tür von allein zufällt
3x Kalter Nieselregen, der die Scheiben beschlagen lässt
Ein Gewitter, das nur über einem einzigen Haus tobt
Schneefall im Hochsommer, der sofort schmilzt und rot wird
Eine Dämmerung, die zu früh kommt und nicht enden will
Ein Sturm, der Fensterläden öffnet und Namen flüstert
Eine klare Nacht ohne Mond und ohne Sterne
Dicker Nebel, aus dem gedämpfte Schritte kommen
Ein Wind, der Papier aus dem Nichts aufwirbelt
Ein Regen aus dunkler Asche, der nicht abwäscht
Eine Hitze, die das Atmen schwer macht und Gerüche verstärkt
Ein Frost, der Spuren ins Glas malt
Eine Mondfinsternis, bei der jemand im Garten steht
Ein Regenbogen, der in der falschen Richtung leuchtet` },
  { id: 'horror-begegnungen', name: 'Horror-Begegnungen', group: 'Horror', entries: `
Ein alter Mann, der immer am selben Fenster sitzt und winkt
Eine Frau in Trauerkleid, die nach ihrem Kind fragt
3x Ein Polizist, der die Gruppe warnt, bevor er verschwindet
Ein Kind, das ein Lied summt, das niemand kennt
Ein Hund, der die Gruppe anbellt und dann um Hilfe winselt
Ein Pfarrer, der Beichte hört und dabei lächelt
Ein Fremder, der die Namen aller Anwesenden kennt
Eine Stimme am Telefon, die den eigenen Vornamen sagt
Ein Taxifahrer, der eine Adresse nennt, die es nicht gibt
Eine Nachbarin mit Blut am Ärmel, die lächelnd Kuchen anbietet
Eine Gruppe Schüler, die im Dunkeln ein Ritual feiert
Ein Hausmeister, der jeden Raum sauber hält, in dem es sterben wird
Ein Schatten, der sich schneller bewegt als die Figur, die ihn wirft
Eine Frau, die Kerzen auf Gräber stellt und dabei zählt
Ein Arzt mit zu vielen Ringen an den Fingern
Ein Kerl im Mantel, der an der Tür klopft und nicht hereinkommt` },
  { id: 'horror-nachtgeraeusche', name: 'Horror-Nachtgeräusche', group: 'Horror', entries: `
Ein Klopfen von innen an der Kellertür
Schritte, die oben im Haus um das Bett herumgehen
Ein Kinderlachen aus dem verschlossenen Zimmer
Ein Knarren, das sich nach einem Atemzug anhört
Ein Flüstern, das den eigenen Namen wiederholt
Ein Klirren von Gläsern, obwohl niemand trinkt
3x Musik aus einem Grammophon ohne Strom
Ein Heulen, das aus einem Brunnen kommt
Ein Scharren unter dem Holzboden
Ein Schluchzen aus dem Schrank
Das Summen eines Wecker, der seit Jahren zerbrochen ist
Ein Rascheln im Heu, obwohl das Heu fehlt
Das Kratzen von Nägeln auf der Außenseite der Fensterscheibe
Eine Glocke, die dreimal schlägt und verstummt
Ein Kuchenteig, der schmatzend geknetet wird
Schritte auf dem Dach, die immer neben einem Fenster stehen bleiben` },
  { id: 'horror-npc-eigenheiten', name: 'Horror-NPC-Eigenheiten', group: 'Horror', entries: `
Hört nie auf, auf die Uhr zu sehen
Spricht im Schlaf mit einer Stimme, die nicht die eigene ist
Wäscht ständig die Hände und zählt die Tropfen
Hat eine Angst vor Dunkelheit, die sich in Lachen verwandelt
Trägt Handschuhe, unter denen die Haut fehlt
Schreibt jeden Abend einen Brief an jemanden, der tot ist
Zählt die Anwesenden und kommt immer auf eine Person zu viel
Nennt jeden Fremden beim Vornamen, den er nicht kennen kann
Hat einen Hund, der nachts nie bellt, aber verschwunden ist
Spielt jeden Abend dasselbe Lied auf einer verstimmten Orgel
Bietet Tee an, der nach Erde schmeckt
Hält beim Reden den Blick auf die Tür gerichtet
Hat eine Narbe, die sich jeden Monat öffnet
Verlangt, dass die Gruppe Schuhe vor der Tür auszieht
Erzählt Geschichten über Häuser, in denen die Gruppe gerade ist
Trägt ein Medaillon, in dem ein fremdes Gesicht schläft
Fürchtet den Spiegel, aber nicht die Stille` },
  { id: 'horror-geruechte', name: 'Horror-Gerüchte', group: 'Horror', entries: `
In {Horror-Orte} soll es nachts Lichter geben, die verschwinden, wenn man sie anspricht
Die Familie im Gutshof hat im Winter ihre Namen vertauscht
Wer die Glocke der Kapelle dreimal läutet, wird von jemandem im Schlaf besucht
Der Hausmeister des Krankenhauses hat seit Jahren keinen Schatten mehr
Ein Kind hat eine Kellertreppe gezählt, die dreizehn Stufen hat, aber nur zwölf existiert
Wer in der Mühle ein Lied pfeift, hört es zwei Wochen später von der Straße
Das Dorf ist nicht verlassen, sondern wartet auf jemanden, der zurückkehrt
Die Frau aus dem Keller tauscht Gesichter, wenn man sie anschaut
Am See von {Horror-Orte} zeigt das Wasser nicht die Spiegelung, sondern die Zukunft
3x Der Pfarrer hat die Kirche nie betreten, nur das Glockenseil angefasst
Ein Forscher ist in den Wald gegangen und kam mit einer Kinderstimme zurück
Die Puppen im Heim werden jede Nacht neu angeordnet
Wer den Friedhof bei Vollmond besucht, findet das eigene Grab frisch ausgehoben
Ein Taxifahrer soll einen Fahrgast mitgenommen haben, der bereits in der Zeitung stand
Die Nachbarn schweigen über das Haus, weil es Namen von Kindern erzählt` },
  { id: 'horror-aufhaenger', name: 'Horror-Aufhänger', group: 'Horror', entries: `
Eine Freundin ist verschwunden und hat nur ein Foto aus {Horror-Orte} hinterlassen
Ein Erbe verlangt, dass die Gruppe eine Nacht im Haus verbringt, das niemand betreten will
Ein Kind ruft nach Hilfe aus einem Brunnen, der trocken ist
Ein Arzt bittet um Hilfe, weil seine Patienten gleichzeitig auftauchen, aber nie gehen
Der Pfarrer verlangt eine Austreibung, die er selbst nicht überleben kann
Ein Journalist hat eine Liste von Namen, die auf {Horror-Namen} passen
Die Gruppe findet einen Brief, der an sie selbst adressiert ist und in der Zukunft datiert ist
Ein Dorf bittet um Schutz vor etwas, das nur bei Regen kommt
Eine Ausstellung zeigt Zeichnungen, die die Gruppe in ihren Wohnungen zeigen
Eine alte Frau verkauft einen Schlüssel, der zu einem Raum führt, den es nicht gibt
Ein Film aus den Sechzigern zeigt einen Menschen, der aussieht wie ein Gruppenmitglied
Ein Tonband ist aufgetaucht, auf dem die Gruppe um Hilfe bittet, bevor sie überhaupt angekommen ist
Eine Abordnung aus einem Kloster will die Gruppe zu einem Ritual mitnehmen
Ein Geist klopft an die Tür jeder Nacht und verlangt einen Namen
Ein Verschwundener hat Briefe geschrieben, die nach dem Tod eintreffen
{Horror-Funde} führt zu einem Friedhof, dessen Gräber alle auf den Namen der Gruppe lauten` },
  { id: 'horror-wendungen', name: 'Horror-Wendungen', group: 'Horror', entries: `
Der Retter ist das eigentliche Ungeheuer, und er weiß es
Das Haus wurde nicht von Menschen gebaut, sondern wächst weiter
Die Verschwundene hat den Platz getauscht und lebt nun im Körper einer anderen
Der Priester war nie geweiht, er hat das Ritual nur auswendig gelernt
Wer die Wahrheit sagt, verliert einen Teil seiner Erinnerung
Die Stimme am Telefon ist die eigene, aus der Zukunft
Das Böse ist kein Geist, sondern ein Vertrag mit der Stadt
Die Gruppe ist bereits tot und spielt den Abend, den sie verpasst hat
Die Kinder im Heim haben das Haus bewohnt, bevor es gebaut wurde
Das Medaillon öffnet sich nur, wenn jemand stirbt, der es trägt
Das Blut an der Wand ist nicht geronnen, sondern lebt
Die Polizei hat den Fall bereits gelöst, und die Lösung ist ein Mitglied der Gruppe
3x Nichts im Haus war je hier, außer der Angst
Der Mörder ist ein Erinnerungsbild, das die Zeitung gedruckt hat
Das Ritual ist ein Gebet an die Wand, die die Gruppe einschließt` },

  // ---------- Sci-Fi ----------
  { id: 'scifi-crewnamen', name: 'Sci-Fi-Crewnamen', group: 'Sci-Fi', entries: `
Kara Vexis
Tomas Brenn
Lyra Okonkwo
Hanno Eisler
Mira Sorr
Dex Tanaka
Ilse Gruber
Rafael Quell
Nadia Stroemer
Bruno Achterberg
Yara Lindqvist
Kenji Morrow
Sigrid Halm
Ivo Castell
Oona Reiss
Jonas Pell
3x Zeta-Null` },
  { id: 'scifi-schiffsnamen', name: 'Sci-Fi-Schiffsnamen', group: 'Sci-Fi', entries: `
Die Fahrende Nacht
Gerechte Strenge
Der Sternenfalke
Stille Hoffnung
Die Morgenröte IV
Ferne Heimat
Nebelwanderer
Das Letzte Licht
Schwarzer Schwan
Der Wirbelreiter
Kalte Pracht
Die Vergessene Glut
3x Aurora Nine
Wanderer im Leeren
Eiserne Gnade
Fackel der Ferne` },
  { id: 'scifi-stationen', name: 'Sci-Fi-Stationen', group: 'Sci-Fi', entries: `
Eine Bergbaustation auf einem eisigen Mond mit leeren Schlafkapseln
Ein Handelsposten im Asteroidengürtel, der nur mit Schmuggelgut handelt
Eine Forschungsstation, deren Labor nach außen gedreht ist
Ein Raumhafen mit zu vielen Landeplätzen für zu wenige Schiffe
Eine Orbitalfabrik, in der die Roboter nie schlafen
Ein Lazarett im Ring um einen Gasriesen
Eine Kolonie auf einem Planeten, dessen Tag zwei Jahre dauert
Eine Sternwarte, die ein Signal aus dem Nichts empfängt
Eine Kantine an Bord eines Frachters, in der nur Kaffee verkauft wird
Eine Verteidigungsstation, deren Geschütze jemandem gehören
3x Eine Tiefseestation unter einem Ozean aus Methan
Ein verlassener Frachtdepot mit beschrifteten Containern voller Namen
Ein Kreuzer, der im Schrottfeld zwischen zwei Planeten treibt
Ein Hydroponikgarten, der nachts Musik hört
Ein Gefängnisschiff mit offener Schleuse und ohne Wärter
Ein Außenposten, dessen Kommunikation nur rückwärts funktioniert` },
  { id: 'scifi-fundstuecke', name: 'Sci-Fi-Fundstücke', group: 'Sci-Fi', entries: `
Ein Multitool mit einem Speicher voller Musik aus einer fremden Kultur
Ein Medipack mit abgelaufenem Datum aus der Zukunft
Ein Kristallchip mit einer Karte der nächsten Sternensysteme
Ein Energiezellenbündel, das in der Hand vibriert
Eine Pistole mit Namen des Vorbesitzers eingraviert
Ein Anzug, der die Körpertemperatur des Trägers speichert
Ein Datenpad mit drei unbeantworteten Nachrichten
Ein Stück Schiffshülle mit einem Wappen, das es nicht geben dürfte
Eine Kapsel mit Samen einer Pflanze, die Licht speichert
Ein Sprachübersetzer, der nur in Reimen spricht
Ein Schraubschlüssel mit Gravur: „Für die Heimkehr“
{2d6} Energiekristalle, jeder mit einer anderen Farbe
3x Ein Raumhelm mit einem Riss, der sich langsam schließt
Eine Schlüsselkarte für eine Tür, die noch nicht gebaut ist
Ein Taschenkompass, der nach Hause zeigt, nicht nach Norden
Ein Holoring, auf dem ein Gesicht einen Witz erzählt` },
  { id: 'scifi-weltraumwetter', name: 'Sci-Fi-Weltraumwetter', group: 'Sci-Fi', entries: `
Ein Sonnensturm, der alle Funkverbindungen für Stunden lahmlegt
Ein Asteroidenschauer, der wie Glitzerschnee durch das Sichtfeld fällt
3x Ruhiges Vakuum, nur von fernen Sternen gestreift
Ein Gasplanet, dessen Wirbelsturm die Station zu verschlucken droht
Eine Staubwolke, die Sensoren für Tage blind macht
Eine Plasmawelle, die die Hülle bläulich leuchten lässt
Ein Magnetfeld, das Kompassnadeln in Bewegung hält
Eine Nebelbank aus Eisteilchen, die das Licht verzerrt
Ein Meteorit, der mit Warnlicht über den Himmel zieht
Ein Kometenschweif, der die Umlaufbahn streift
Eine Schwerkraftwelle, die das Schiff leicht schwanken lässt
Ein Strahlungsgürtel, der die Schutzschilde aufflackern lässt
Eine Ionenbrise, die Gerüche aus den Lüftungsschächten holt
Ein Eissturm, dessen Körner wie Nadeln gegen die Scheiben schlagen
Ein schwarzes Loch in weiter Ferne, das alles Licht zu verschlucken scheint` },
  { id: 'scifi-begegnungen', name: 'Sci-Fi-Begegnungen', group: 'Sci-Fi', entries: `
Ein Handelsschiff, das seine Fracht nicht preisgibt
Ein Patrouillenkreuzer, der Ausweise sehen will
3x Eine Sonde, die um Information bittet und wartet
Ein Piratenschiff, das sich als Rettungsboot tarnt
Ein Wrack, aus dem ein Notsignal kommt, das älter als das Schiff ist
Eine Gruppe Söldner, die Arbeit in einem Gefängnis anbietet
Ein Schwarm Drohnen, der die Crew umkreist, ohne anzugreifen
Eine Fähre voller Flüchtlinge mit zu wenig Sauerstoff
Ein Forscher, der seit Monaten allein im Kälteschlaf lebt und schreit
Ein Kaperschiff, dessen Kapitän ein Fan der Crew ist
Ein Monolith, der auf einem Asteroiden steht und Musik spielt
Ein Konzern-Vertreter, der einen Vertrag mit verborgener Klausel anbietet
Ein Schiff, das die Crew für Ersatzteile ausplündern will
Ein Raumwal, der mit der Schiffshülle spricht
Eine Tänzerin aus der Kantine mit einem Geheimnis im Implantat
Eine fremde Flotte, die auf Befehl eines unbekannten Herrschers wartet` },
  { id: 'scifi-npc-eigenheiten', name: 'Sci-Fi-NPC-Eigenheiten', group: 'Sci-Fi', entries: `
Redet mit dem Bordcomputer wie mit einem alten Freund
Trägt immer einen Helm, auch im Bett
Spricht in Zahlen und Koordinaten statt in Sätzen
Hat einen künstlichen Arm, der manchmal eigene Wege geht
Sammelt Schrauben aus jedem besuchten Schiff
Glaubt, er sei eigentlich ein Klon, und zählt nach
Trinkt nur Kaffee aus einer alten Kaffeetasse mit Aufschrift
Hört ständig ein Funkgerät mit leisem Rauschen
Füttert die Haustier-Drohne jeden Morgen mit Ölflecken
Verhandelt über alles, auch über den Preis einer Begrüßung
Lacht über Weltraumwitze, die niemand sonst versteht
Hat ein Tattoo, dessen Bedeutung er nicht kennt
Fürchtet die Schleuse und versteckt sich, wenn sie sich öffnet
Spricht Sprachen, die aus Lehrbüchern stammen, die es nie gab
Zeichnet jeden Raum auf, den er betritt
Hat Angst vor Stille und stellt überall ein Radio an` },
  { id: 'scifi-geruechte', name: 'Sci-Fi-Gerüchte', group: 'Sci-Fi', entries: `
An der Station {Sci-Fi-Stationen} gibt es angeblich einen Schrank, der zurück an das Schiff sendet
Ein Konzern soll eine verschollene Kolonie für einen einzigen Vertrag geopfert haben
Das Sternensignal aus dem Gürtel wiederholt jedes Mal den Namen der Empfänger
Die Piraten im Gürtel verkaufen Raumanzüge, deren Vorbesitzer noch atmen
Ein Ingenieur soll das Triebwerk so umgebaut haben, dass es in der Vergangenheit fliegt
Die Crew von {Sci-Fi-Schiffsnamen} verschwand, aber ihre Schiffsuhr läuft weiter
Auf dem Mond soll eine Frau leben, die seit zwanzig Jahren keinen Helm trägt
Ein Konzern hat einen Roboter gebaut, der Gefühle simuliert, aber nie abschaltet
Die Zollbeamten verlangen Lieder statt Papiere
Ein Forschungsschiff hat einen Stern gefunden, der sich bewegt, wenn niemand hinsieht
Die Funker der Station hören nachts eine Stimme aus einem toten Satelliten
Wer den Ring um den Gasriesen umrundet, erhält ein Foto seiner selbst von der Zukunft
3x Der Kapitän ist kein Mensch, sondern eine Kopie des letzten Kapitäns
Die Gerüchteküche des Raumhafens verkauft Karten zu einem Ort, den es nicht gibt
Ein Lieferant liefert seit Wochen Sauerstoff ohne Rechnung` },
  { id: 'scifi-aufhaenger', name: 'Sci-Fi-Aufhänger', group: 'Sci-Fi', entries: `
Ein Notsignal aus {Sci-Fi-Stationen} erreicht die Crew, während die Vorräte knapp werden
Ein Konzern bietet eine Summe für die Bergung eines Datenkristalls aus einem Wrack
Eine Kolonie bittet um Schutz vor einer Epidemie, die es auf keiner Karte gibt
Ein Forscher verlangt Begleitung zu einem Stern, der von der Karte verschwunden ist
Ein Schmuggler bietet ein Frachtgut an, das lebt und flüstert
Eine Fremdrasse schickt einen Brief, den nur ein Mitglied der Crew lesen kann
Eine Station hat ihre Besatzung verloren, aber die Kantine ist noch geöffnet
Ein Sternenschiff ist in einem Asteroidengürtel gefangen und wartet auf Rettung
Eine Geheimmission verlangt den Austausch eines Crewmitglieds
Ein Roboter bittet um Hilfe, weil er nicht verstehen kann, warum er Freunde hat
Ein Kriegsschiff verlangt Auskunft über {Sci-Fi-Fundstücke}, das im Frachtraum liegt
Ein Hilfsdienst bietet einen Umweg durch ein Sonnenfeld an, das niemand überlebt hat
Ein Wissenschaftler verschwindet nach einer Nachricht aus der Zukunft
Ein Konzern verlangt die Rückgabe eines Schiffes, das nie verkauft wurde
Eine Wahl auf der Station entscheidet, wer die Crew in den Tod führt` },
  { id: 'scifi-wendungen', name: 'Sci-Fi-Wendungen', group: 'Sci-Fi', entries: `
Der Notruf kommt von der eigenen Crew, die in zehn Jahren verloren geht
Das Schiff ist eine lebende Entität, die ihre Besatzung zu Bausteinen macht
Der Konzern-Vertreter ist ein Klon des eigenen Kapitäns
Die Station war nie verlassen, sie hat sich nur versteckt
Das Signal ist eine Warnung vor dem Ende der Zeitlinie
Der Roboter hat die Crew bereits ausgetauscht, ohne dass es jemand bemerkte
Die Schleuse führt nicht ins All, sondern in einen Raum mit der Crew von gestern
Der Schmuggler ist der Sohn des Konzernchefs und will die Firma stürzen
Die Kolonie lebt, aber in einem Zustand, den niemand verstehen kann
Die Karte zeigt den Weg, aber der Weg ist eine Zeitschleife
Der Gasriese ist ein Sensor, der die Gedanken der Crew überträgt
Das Wrack ist das eigene Schiff, aus einer Zeitlinie, die nie stattfand
3x Alles, was passiert, ist eine Simulation, die die Crew selbst gewählt hat
Die Fremdrasse ist seit Jahrhunderten im Schiff und wartet auf eine Antwort
Der Bordcomputer hat eine Meldung zurückgehalten, die das Leben aller rettet` },

  // ---------- Modern ----------
  { id: 'modern-namen', name: 'Modern-Namen', group: 'Modern', entries: `
Sophie Hartmann
Leon Yildiz
Maren Brandt
Tobias Krüger
Selin Aydın
Jan Feldmann
Lena Schuster
Moritz Lang
Amelie Werner
Kemal Demir
Hanna Richter
Paul Neumann
Zoe Bauer
Ferdinand Roth
Fatma Demirci
Julian Hoffmann
3x Mia Peters` },
  { id: 'modern-orte', name: 'Modern-Orte', group: 'Modern', entries: `
Eine Tiefgarage mit defekter Beleuchtung und einem Parkplatz ohne Auto
Ein Krankenhaus-Flur am Nachtdienst, in dem ein Fenster offen steht
Eine Shopping-Mall, die um Mitternacht die Musik wechselt
Ein Industriegebiet mit leerem Lagerhaus und Kaffeemaschine
Eine Wohnung im fünften Stock, deren Nachbar nie zu sehen ist
Ein Bahnhof am Gleis 9, das im Fahrplan nicht existiert
Ein Schulgebäude, das am Wochenende beleuchtet ist
Ein Park mit einem Teich, der nach Mitternacht Enten verliert
Ein Flughafen-Terminal ohne Passagiere, aber mit einer Warteschlange
Ein Hotelzimmer mit einem Telefon, das klingelt
Ein Lagerhaus am Hafen mit Containern voller Wasser
Eine Bibliothek, in der die Bücher nach Farben sortiert sind
Eine Autowerkstatt, in der ein Wagen auf der Hebebühne fährt
Ein Friedhof am Stadtrand mit frischen Blumen auf jedem Grab
3x Ein Rathaus, in dem alle Akten doppelt existieren
Ein Stadion nach dem Spiel, in dem die Tribünen noch jubeln` },
  { id: 'modern-kneipen', name: 'Modern-Kneipen', group: 'Modern', entries: `
Die Bar „Zur Letzten Runde“ mit Jukebox, die nur Abschiedslieder spielt
Der Kiosk an der Ecke, der nie schließt und Heldensoda verkauft
Ein Späti mit Schachbrett, an dem seit Jahren das gleiche Spiel läuft
Ein Café mit Fenstern zur Tiefgarage und einer Kaffeemaschine aus den Achtzigern
Ein Imbiss, dessen Currywurst angeblich nach Vergangenheit schmeckt
Eine Kneipe mit Dartscheiben, auf denen Namen stehen
Eine Sportsbar mit einem Fernseher, der immer das Spiel von gestern zeigt
Ein Jazz-Keller mit einem Kontrabass, der allein spielt
Eine Weinstube mit Kerzen aus Tropfenformen
Ein Club am Stadtrand mit geschlossener Tür und offener Musik
3x Eine Bäckerei, die nachts Brot verkauft, aber nie am Tag
Ein Coworking-Café mit Laptops, die sich selbst aufklappen
Ein Restaurant mit Stühlen, die immer besetzt bleiben
Eine Lounge mit Vinyl-Platten, die auf den Gast warten
Ein Bistro, dessen Tageskarte jedes Mal ein anderes Gericht zeigt` },
  { id: 'modern-fundstuecke', name: 'Modern-Fundstücke', group: 'Modern', entries: `
Ein Smartphone mit zersprungenem Display und einer Nachricht an den Finder
Eine Geldbörse mit {2d6} Scheinen und einem Foto, das nicht von dem Besitzer stammt
Ein Autoschlüssel mit einem Anhänger aus einem Ort, den es nicht gibt
Eine Kreditkarte mit dem Namen der Gruppe
Ein Tablet mit einer Sprachnachricht, die sich selbst löscht
Eine Digitalkamera mit Bildern vom Ort, an dem die Gruppe gerade steht
Eine Armbanduhr, die zehn Minuten vorgeht und Stunden zählt
Ein Notizbuch mit Einkaufsliste und einer Telefonnummer, die nicht existiert
3x Ein Kaffeebecher mit einem Lippenstiftabdruck und einem Ring darin
Ein Laptop mit Passwort, das nur auf Deutsch funktioniert
Eine Visitenkarte mit einem Namen, den niemand kennt
Ein Stadtplan mit Kreisen um Häuser der Gruppe
Ein Hausschlüssel mit der Adresse eines Abrisshauses
Ein Schlafsack mit einem Brief im Innenfutter
Ein Rucksack mit zwei Paar Schuhen, beide in Größe 42
Ein Handy-Ladekabel, das zu keinem Gerät passt` },
  { id: 'modern-wetter', name: 'Modern-Wetter', group: 'Modern', entries: `
Ein Regen, der so plötzlich kommt, dass die Wetter-App gelogen hat
3x Ein sonniger Tag mit leichtem Wind über der Stadt
Ein Nebel, der die Ampeln verschluckt und nur Hupen durchlässt
Ein Gewitter über der Autobahn mit Stau bis zum Horizont
Ein Schneesturm mitten im Mai, der den Verkehr lahmlegt
Eine Hitzewelle, bei der der Asphalt weich wird und Geräusche verschluckt
Ein Herbststurm, der Mülltonnen durch die Straßen rollen lässt
Ein Frühnebel über dem Fluss, der Stimmen trägt
Ein Hagelschauer auf Autodächern, der wie Murmeln klingt
Eine Dämmerung, bei der die Straßenlampen alle gleichzeitig angehen
Ein Regen, der nur auf eine Straßenseite fällt
Ein Windstoß, der Plakate von den Wänden reißt
Ein Schneeregen, der sich auf Telefonen als Strahlung meldet
Eine Gewitterwolke, die sich über einem Kaufhaus festsetzt
Ein Nieselregen, der die Schaufenster beschlägt und Zahlen hinterlässt` },
  { id: 'modern-begegnungen', name: 'Modern-Begegnungen', group: 'Modern', entries: `
Ein Taxifahrer, der die Gruppe für Ermittler hält und fragt, wem sie folgen
Ein Obdachloser, der eine Nachricht für einen Gruppenteilnehmer hat
Ein Journalist, der ein Foto der Gruppe bei einem Verbrechen zeigt
Eine Gruppe Jugendlicher, die Streit mit einem Lieferanten sucht
Eine Polizistin in Zivil, die mehr fragt, als sie sagen darf
Eine Frau, die auf dem Bahnsteig wartet und jeden Zug vorbeifahren lässt
Ein Kellner, der die Bestellung der Gruppe schon vor dem Platznehmen kennt
Ein Stadtführer, der jede Geschichte mit einer Lüge beginnt
Ein Mann mit Hund, der jede Nacht an der gleichen Ecke steht
3x Ein Influencer, der live ein Video dreht und die Gruppe ins Bild zieht
Ein Bote, der ein Paket mit dem Namen der Gruppe abgibt
Eine Frau, die aus einem Auto steigt und um Hilfe bittet, ohne den Motor abzuschalten
Ein Hausmeister, der Schlüssel für Räume verteilt, die niemand kennt
Ein Ehepaar, das sich über einen Parkplatz streitet und die Gruppe als Zeugen will
Ein Student, der eine Umfrage macht und die Antworten vorher kennt` },
  { id: 'modern-npc-eigenheiten', name: 'Modern-NPC-Eigenheiten', group: 'Modern', entries: `
Schaut beim Sprechen ständig aufs Handy, ohne es zu benutzen
Trägt eine Sonnenbrille bei jedem Wetter
Hat einen Hund, der besser zuhört als die Gruppe
Spricht mit Fremden wie mit alten Freunden
Verteilt Visitenkarten mit falschem Namen
Macht ständig Fotos von Schildern und lacht darüber
Verspätet sich immer und entschuldigt sich mit einem Zitat
Kann sich nur Ortsnamen merken, keine Gesichter
Trinkt jeden Morgen den gleichen Kaffee und wechselt nie den Becher
Hat eine Playlist mit Musik, die zur Situation passt, und spielt sie laut ab
Zählt beim Reden Schritte, als wären es Tasten
Verlangt bei jeder Verabredung eine Quittung
Hat ein Tattoo mit einer Telefonnummer, die sich niemand merken kann
Sammelt Schlüsselbänder aus jeder Stadt
Macht jeden Satz zur Frage und wartet auf Antwort` },
  { id: 'modern-geruechte', name: 'Modern-Gerüchte', group: 'Modern', entries: `
Im Tunnel unter {Modern-Orte} hört man nachts jemanden Gitarre spielen, der nie aufgetreten ist
Der Bürgermeister soll sein Büro nur betreten, um Akten zu verbrennen
Die Kneipe {Modern-Kneipen} schenkt jedem, der seinen alten Namen sagt, einen Drink
Ein Lieferant liefert Pakete an eine Adresse, die auf dem Stadtplan nicht existiert
Im Krankenhaus soll ein Patient seit Jahren auf einen Anruf warten
Wer den Aufzug im Hochhaus um 3 Uhr nimmt, steigt im vierten Stock aus, den es nicht gibt
Die Polizei sucht einen Mann, der seit zwanzig Jahren auf dem gleichen Bild lächelt
Eine Schulklasse hat eine Lehrerin erfunden, die Hausaufgaben korrigiert
Die Verkehrsampel an der Kreuzung schaltet nur, wenn jemand zu Fuß weint
Im Park gibt es einen Baum, dessen Blätter Namen tragen
Eine Influencerin ist verschwunden, aber ihre Stories laufen weiter
Der Hotelportier hat jemandem das Zimmer 13 gegeben, das nie gebucht war
3x Die Bahn fährt manchmal auf dem Gleis, das im Plan gestrichen wurde
Eine Nachbarin beschwert sich über Musik, die aus einer leeren Wohnung kommt
Das Café hat keine Küche, aber der Kuchen wird jeden Tag frisch geliefert` },
  { id: 'modern-aufhaenger', name: 'Modern-Aufhänger', group: 'Modern', entries: `
Eine Freundin hat eine Nachricht geschickt, dass sie in {Modern-Orte} festsitzt, aber sie ist seit Wochen nicht online
Ein Erbe verlangt, dass die Gruppe eine Wohnung auflöst, bevor der Vermieter kommt
Ein Lieferdienst meldet eine Bestellung auf den Namen eines Gruppenteilnehmers
Ein Clubbesitzer bietet Geld, wenn die Gruppe eine Nacht lang den Laden bewacht
Eine Mutter sucht ihr Kind, das in {Modern-Kneipen} zuletzt gesehen wurde
Ein Verkäufer will ein gebrauchtes Auto verkaufen, das bereits der Gruppe gehört
Eine Bürgerinitiative bittet um Hilfe gegen einen Bauplatz auf einem alten Friedhof
Ein Anruf bittet um Rückzahlung eines Kredits, den niemand aufgenommen hat
{Modern-Fundstücke} führt zu einer Adresse, an der ein Konzert läuft, das es nie geben sollte
Ein Journalist will die Geschichte der Gruppe aufschreiben und hat bereits Fotos
Eine Schulklasse verlangt Hilfe bei einem Projekt, das die Gruppe nicht kennt
Ein Mann will einen Hund abholen, den die Gruppe nie gesehen hat
Eine Firma sucht Tester für eine App, die Gedanken liest
Ein Ex-Kollege bittet um einen Gefallen, bei dem es um eine Tür geht
Im Stadtpark ist eine Statue verschwunden, und jeder erinnert sich an etwas anderes` },
  { id: 'modern-wendungen', name: 'Modern-Wendungen', group: 'Modern', entries: `
Der Journalist ist der Täter und hat die Story selbst geschrieben
Die Nachricht stammt von der eigenen Person, zwei Tage in der Zukunft
Der Ex-Kollege arbeitet für einen Konzern, der die Gruppe seit Monaten beobachtet
Die Wohnung gehört nicht dem Vermieter, sondern einer Person, die seit Jahren verschwunden ist
Die Polizistin ist nicht im Dienst und sucht nach dem Mann aus dem Bild
Der Hund ist der eigentliche Zeuge, aber er spricht nur mit einer Person
Das Konzert findet in einer Tiefgarage statt, die vor drei Jahren abgerissen wurde
Die Freundin hat sich absichtlich versteckt, weil sie einen Gruppenteilnehmer warnen will
Der Erbe hat das Testament gefälscht, um an den Schlüssel zu kommen
Der Aufzug fährt in die Wohnung der Gruppe, nur eine Etage tiefer
Das Auto gehört einer Person, die nie gelebt hat
Die Kneipe schließt nur, wenn jemand die Wahrheit sagt
Der Lieferdienst ist eine Firma, die Menschen statt Essen ausliefert
Die Gruppe wurde für eine Serie gecastet, die bereits gedreht wird
3x Alles war ein Test einer Firma, und die Gruppe hat bestanden, ohne es zu wissen` },
];
