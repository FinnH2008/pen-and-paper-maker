// Beispielabenteuer „Die Glocke im Krähenmoor“ – ein vollständiger Abend für 2 bis 4 Helden.
// Reine Daten: läuft auch in Node. demoCampaign() liefert bei jedem Aufruf eine neue Kampagne.
import { newCampaign, newScene, newChar, newToken, newNode } from '../core/state.js';
import { generateMap } from '../core/mapgen.js';
import { isWalkable } from './terrain.js';
import { SYSTEMS } from './systems.js';

/* ───────────── Figuren ───────────── */

const hp = (n) => ({ cur: n, max: n });
const items = (list) => Object.fromEntries(list.map(([name, art, text = '', qty = 1, roll = ''], i) => [`i${i + 1}`, { id: `i${i + 1}`, name, qty, art, text, roll, cat: 'item', n: i + 1 }]));

const hero = (id, name, art, color, desc, [lp, mut, kraft, geschick], stuff) =>
  newChar({ id, name, kind: 'pc', art, color, desc, values: { lp: hp(lp), mut, kraft, geschick }, items: items(stuff) });

const HEROES = () => [
  hero('rika', 'Rika Falk', 'gi:hunter-eyes', '#6fbf73', 'Jägerin vom Rand des Moors. Spricht wenig, sieht alles.', [12, 3, 2, 5],
    [['Jagdbogen', 'gi:archer', 'Schießt weit und leise.', 1, '1d8+@geschick'], ['Zunderdose', 'gi:campfire']]),
  hero('tomas', 'Bruder Tomas', 'gi:monk-face', '#e9b949', 'Wanderprediger mit mehr Zweifeln als Predigten.', [11, 5, 2, 3],
    [['Laterne', 'gi:candles', 'Brennt die ganze Nacht.'], ['Gebetbuch', 'gi:open-book'], ['Verbandszeug', 'gi:health-potion', 'Heilt 1W6 Lebenspunkte.', 3, '1d6']]),
  hero('jost', 'Jost Eisenfaust', 'gi:blacksmith', '#e5533d', 'Schmied auf der Walz. Erst Hammer, dann Fragen.', [16, 3, 5, 2],
    [['Schmiedehammer', 'gi:anvil', 'Schwer, aber ehrlich.', 1, '1d10+@kraft'], ['Seil, 15 Meter', 'gi:rope-coil']]),
  hero('mira', 'Mira Nachtigall', 'gi:juggler', '#d56bb0', 'Gauklerin mit flinken Fingern und noch flinkerer Zunge.', [10, 4, 2, 4],
    [['Wurfmesser', 'gi:knife-thrust', '', 4, '1d4+@geschick'], ['Würfelbecher', 'gi:rolling-dices', 'Die Würfel sind vielleicht gezinkt.']]),
];

const npc = (id, name, art, color, { desc, gm, lp = 10, shared = true, ai }) => newChar({
  id, name, kind: 'npc', art, color, desc, gm, shared, values: { lp: hp(lp) },
  ai: { on: true, memory: '', voice: '', voiceFx: '', ...ai },
});

const NPCS = () => [
  npc('hedda', 'Hedda Brandt', 'gi:woman-elf-face', '#c98a5a', {
    desc: 'Wirtin des Schiefen Krugs. Rote Augen, mehlige Schürze, die Hände kommen nicht zur Ruhe.',
    gm: 'Lenes Mutter. Sagt die Wahrheit, weiß aber nichts von damals. Wird laut, wenn jemand trödelt.',
    ai: {
      persona: 'Du bist Hedda Brandt, Wirtin eines Gasthauses im Moordorf Krähenfurt. Du bist warmherzig, resolut und gerade außer dir vor Angst um deine Tochter Lene. Du sprichst in kurzen, hastigen Sätzen, duzt jeden und nennst Fremde „Kindchen“. Manchmal bricht dir die Stimme.',
      knows: 'Lene ist neun und seit Mitternacht fort, ihr Bett ist noch warm gewesen. Seit drei Nächten läutet eine Glocke, obwohl das Dorf keine hat. Lene erzählte von einer „Frau mit nassen Haaren“, die am Fenster sang. Sie hat ein Bild davon gemalt. Von ihrem Großvater hatte Lene ein silbernes Glöckchen. Der alte Totengräber Anselm kennt die alten Geschichten. Der Müller Reth ist seit Tagen seltsam und kauft keinen Schnaps mehr.',
      goal: 'Du willst die Fremden dazu bringen, sofort nach Lene zu suchen. Du bietest alles an, was du hast: freie Kost, dein Erspartes, das Glöckchen.',
    },
  }),
  npc('anselm', 'Anselm Grau', 'gi:hooded-figure', '#7d8c8a', {
    desc: 'Der Totengräber. Alt, krumm, riecht nach Erde und Wacholderschnaps.',
    gm: 'Sein Großvater half, Mathilda zu versenken. Er schämt sich und rückt nur heraus, wenn man freundlich ist oder ihm das Glöckchen zeigt.',
    ai: {
      persona: 'Du bist Anselm Grau, ein brummiger alter Totengräber. Du sprichst langsam, knurrig und in Bildern vom Graben und Begraben. Du traust Fremden nicht, wirst aber weich, wenn jemand ehrlich und respektvoll ist. Du weichst Fragen zuerst aus.',
      knows: 'Vor hundert Jahren lebte hier die Glockengießerwitwe Mathilda Sorn. Als das Fieber kam, nannte man sie Hexe und versenkte sie samt ihrer letzten Glocke im Moor. Dein Großvater war dabei. Die Wäscherinnen singen noch heute: „Wo drei Weiden weinen, schläft die eiserne Zunge. Ruf sie nicht Hexe, ruf sie beim Namen.“ Die eiserne Zunge ist der Klöppel der Glocke.',
      goal: 'Du willst, dass der Spuk endet, ohne dass das ganze Dorf erfährt, was deine Familie getan hat. Wissen gibst du nur häppchenweise preis.',
    },
  }),
  npc('reth', 'Korbinian Reth', 'gi:windmill', '#d9dfe0', {
    desc: 'Der Müller. Freundlich, schwitzt trotz der Kälte, Mehl auf dem Mantel und schwarzer Schlamm an den Stiefeln.',
    gm: 'Führt seit drei Nächten Schlafwandler ins Moor, damit die Ertrunkene seinen kranken Sohn Jonas verschont. Kein Bösewicht, sondern verzweifelt.',
    ai: {
      persona: 'Du bist Korbinian Reth, Müller von Krähenfurt. Du redest viel, übertrieben freundlich und lachst an den falschen Stellen. Wenn man dich in die Enge treibt, wirst du erst patzig, dann brichst du in dich zusammen und flehst.',
      knows: 'Dein Sohn Jonas lag im Fieber, bis die Frau im Moor dir im Traum versprach, ihn zu verschonen, wenn du ihr Kinder bringst. Du hast Schlafwandler bis zu den drei Weiden geführt, auch Lene. Du weißt, dass sie in der versunkenen Kapelle schläft. Die Wahrheit sagst du nur, wenn man Beweise hat oder dir Hilfe für Jonas verspricht.',
      goal: 'Du willst deinen Sohn retten und nicht am Galgen enden. Du lenkst den Verdacht auf das Nachbardorf: Lene sei bestimmt die Landstraße entlanggelaufen.',
    },
  }),
  npc('mathilda', 'Die Frau mit den nassen Haaren', 'gi:floating-ghost', '#63b3aa', {
    desc: 'Eine bleiche Gestalt, aus deren Haar unablässig Wasser rinnt.', lp: 30, shared: false,
    gm: 'Mathilda Sorn. Im Finale in „Figuren“ für Spieler sichtbar machen (oder im Story-Reiter), dann können die Helden mit ihr reden.',
    ai: {
      voiceFx: 'water',
      persona: 'Du bist der Geist einer vor hundert Jahren ertränkten Frau. Du sprichst leise, langsam und feierlich, in kurzen Sätzen voller Wasser-Bilder. Du bist verbittert und einsam, nicht grausam. Wirst du bei deinem Namen genannt, stockst du und erinnerst dich daran, ein Mensch gewesen zu sein.',
      knows: 'Du hast Glocken gegossen. Als das Fieber kam, gab dir das Dorf die Schuld und band dich an deine letzte Glocke. Niemand hat je deinen Namen auf einen Stein geschrieben. Ohne ihren Klöppel kann deine Glocke dich nicht zur Ruhe läuten. Die schlafenden Kinder sind dir Gesellschaft, du willst ihnen nichts tun – aber wer schläft, ertrinkt irgendwann.',
      goal: 'Du willst, dass dein Name ausgesprochen und die Wahrheit bekannt wird. Wer dich Hexe nennt, den weist du zurück.',
    },
  }),
  npc('lene', 'Lene Brandt', 'gi:baby-face', '#f0c874', {
    desc: 'Neun Jahre alt, barfuß, die Augen halb geschlossen.', lp: 6, shared: false,
    gm: 'Schläft bis zum Ende. Wird sie geweckt und ist sichtbar, kann sie erzählen, was sie geträumt hat.',
    ai: {
      persona: 'Du bist Lene, ein neunjähriges Mädchen, gerade aus einem langen Traum erwacht. Du sprichst kindlich, verschlafen und in einfachen Sätzen.',
      knows: 'Im Traum war eine nasse Frau, die gesungen hat. Sie war traurig, weil niemand mehr weiß, wie sie heißt. Du hattest das Glöckchen von Opa.',
      goal: 'Du willst heim zu deiner Mama.',
    },
  }),
];

const MONSTERS = () => [
  newChar({ id: 'moorganger', name: 'Moorgänger', kind: 'monster', art: 'gi:shambling-zombie', color: '#8cc084', values: { lp: hp(7) },
    desc: 'Ein Schlafwandler von einst, voller Schlamm.', gm: 'Angriff 1W20+2 gegen Ziel 11, Schaden 1W4. Weicht vor dem Silberglöckchen zurück.' }),
  newChar({ id: 'wachter', name: 'Ertrunkener Wächter', kind: 'monster', art: 'gi:raise-zombie', color: '#5b9bd5', values: { lp: hp(10) },
    desc: 'Verrostete Rüstung, Wasser statt Atem.', gm: 'Angriff 1W20+3 gegen Ziel 11, Schaden 1W6. Erstarrt kurz, wenn man „Mathilda“ ruft.' }),
];

/* ───────────── Karten ───────────── */

/** Nächstes freies, begehbares Feld bei (x, y) – nicht auf Möbeln oder schon gesetzten Figuren. */
function freeSpot(map, taken, x, y) {
  const blocked = (cx, cy) => taken.has(`${cx},${cy}`) || map.tokens.some((t) => {
    const r = Math.max(t.size, 1) / 2;
    return Math.abs(t.x - cx - 0.5) < r && Math.abs(t.y - cy - 0.5) < r;
  });
  let best = null, dist = Infinity;
  map.rows.forEach((row, cy) => {
    for (let cx = 0; cx < row.length; cx++) {
      const d = Math.hypot(cx - x, cy - y);
      if (d < dist && isWalkable(row[cx]) && !blocked(cx, cy)) { dist = d; best = [cx, cy]; }
    }
  });
  const [cx, cy] = best || [Math.floor(x), Math.floor(y)];
  taken.add(`${cx},${cy}`);
  return { x: cx + 0.5, y: cy + 0.5 };
}

function buildScene(id, name, gen, over, place) {
  const map = generateMap(gen), taken = new Set(), tokens = {};
  map.tokens.forEach((t, i) => { const tid = `${id}_p${i}`; tokens[tid] = newToken({ ...t, color: t.color || '#d9dfe0', id: tid }); });
  let z = 1;
  const add = (tid, x, y, opts) => {
    const pos = freeSpot(map, taken, x, y);
    tokens[`${id}_${tid}`] = newToken({ id: `${id}_${tid}`, ...pos, z: z++, ...opts });
  };
  place(add, map);
  return newScene({ id, name, w: map.w, h: map.h, rows: map.rows, tint: map.tint, weather: map.weather, tokens, ...over });
}

const figure = (c, extra = {}) => ({ name: c.name, art: c.art, color: c.color, char: c.id, ...extra });
const prop = (name, art, color, extra = {}) => ({ layer: 'prop', name, art, color, ...extra });

function scenes(chars) {
  const c = (id) => chars[id];
  const party = (add, x, y, vision = 0) => ['rika', 'tomas', 'jost', 'mira'].forEach((id, i) => add(id, x + (i % 2), y + Math.floor(i / 2), figure(c(id), { vision })));
  return [
    buildScene('krug', 'Gasthaus Zum Schiefen Krug', { type: 'tavern', theme: 'tavern', w: 26, h: 18, seed: 3 }, { tint: 'dusk' }, (add) => {
      party(add, 8, 11);
      add('hedda', 11, 8, figure(c('hedda'), { info: 'Die Wirtin ringt die Hände.' }));
      add('anselm', 5, 5, figure(c('anselm'), { info: 'Ein alter Mann, allein mit seinem Krug.' }));
      add('reth', 12, 11, figure(c('reth'), { info: 'Seine Stiefel sind voller schwarzem Schlamm.' }));
    }),
    buildScene('moor', 'Das Krähenmoor', { type: 'forest', theme: 'swamp', w: 34, h: 24, seed: 3 },
      { tint: 'night', weather: 'fog', fog: { mode: 'auto' } }, (add) => {
        party(add, 1, 10, 6);
        add('m1', 12, 12, figure(c('moorganger'), { hidden: true }));
        add('m2', 14, 14, figure(c('moorganger'), { hidden: true, name: 'Moorgänger 2' }));
        add('m3', 16, 12, figure(c('moorganger'), { hidden: true, name: 'Moorgänger 3' }));
        add('weide1', 27, 5, prop('Weinende Weide', 'gi:willow-tree', '#9fc27a', { size: 2, info: 'Drei alte Weiden. Ihre Zweige hängen bis ins Wasser.', link: { t: 'node', id: 'weiden' } }));
        add('weide2', 29, 8, prop('Weinende Weide', 'gi:willow-tree', '#8fb56c', { size: 2 }));
        add('weide3', 25, 8, prop('Weinende Weide', 'gi:willow-tree', '#a9c884', { size: 2 }));
        add('kloeppel', 27, 7, prop('Eiserner Klöppel', 'gi:flanged-mace', '#b9c2c8', { hidden: true }));
      }),
    buildScene('gruft', 'Die versunkene Kapelle', { type: 'dungeon', theme: 'crypt', w: 30, h: 22, seed: 3 },
      { tint: 'cave', fog: { mode: 'auto' } }, (add) => {
        party(add, 5, 4, 5);
        add('w1', 14, 8, figure(c('wachter'), { hidden: true }));
        add('w2', 15, 10, figure(c('wachter'), { hidden: true, name: 'Ertrunkener Wächter 2' }));
        add('glocke', 19, 16, prop('Die versunkene Glocke', 'gi:ringing-bell', '#d8e4e8', { size: 2, light: 3, info: 'Eine Glocke, grün von hundert Jahren im Wasser. Ihr Klöppel fehlt.', link: { t: 'node', id: 'finale' } }));
        add('mathilda', 20, 17, figure(c('mathilda'), { hidden: true, size: 1.5 }));
        add('lene', 18, 18, figure(c('lene'), { hidden: true, info: 'Sie schläft. Ihre Füße sind nass.' }));
      }),
  ];
}

/* ───────────── Handouts ───────────── */

const HANDOUTS = [
  ['zeichnung', 'Lenes Zeichnung', 'gi:quill-ink', `Mit Kohle auf die Rückseite einer Rechnung gemalt:

Eine Frau mit **sehr langen Haaren**, von denen Striche tropfen. Neben ihr eine große Glocke – *ohne etwas darin*. Dahinter drei Bäume, die ihre Zweige hängen lassen.

Darunter in krakeliger Schrift: *„Sie ist nicht böse. Sie hat nur ihren Namen verloren.“*`],
  ['chronik', 'Aus der Kirchenchronik von Krähenfurt', 'gi:tied-scroll', `*Herausgerissene Seite, stockfleckig.*

> Im Jahr des großen Fiebers ward die Witwe **Mathilda Sorn**, Gießerin der Glocken, der Hexerei bezichtigt. Die Gemeinde band sie an ihr letztes Werk und übergab beides dem Moor.
>
> Den Klöppel aber nahm man ihr zuvor ab, auf dass die Glocke nie wider die Täter läute.

Am Rand, in anderer Tinte: *Gott vergebe uns.*`],
  ['lied', 'Das Lied der Wäscherinnen', 'gi:sing', `*Wo drei Weiden weinen,*
*schläft die eiserne Zunge.*
*Weck sie mit den Händen,*
*nicht mit dem Schwert.*

*Ruf sie nicht Hexe,*
*ruf sie beim Namen,*
*dann läutet die Tiefe*
*zum letzten Mal.*`],
  ['zettel', 'Zettel aus der Tasche des Müllers', 'gi:stabbed-note', `Hastig mit Bleistift:

> Erste Nacht: der Gerberjunge. Zweite: die alte Trude. Dritte: **die Kleine vom Krug**.
>
> Sie sagt, dann bleibt Jonas am Leben. Noch eine. Nur noch eine.
>
> *Verzeih mir, Hedda.*`],
];

/* ───────────── Story ───────────── */

const v = (name, val, op = '+') => ({ t: 'var', v: name, op, val });
const set = (name, val) => v(name, val, '=');
const give = (id) => ({ t: 'handout', id });
const sfx = (id) => ({ t: 'sfx', id });
const log = (text) => ({ t: 'log', text });
const when = (name, op, val) => ({ v: name, op, val });
const probe = (formula, dc, fail = '') => ({ formula, dc, fail });
/** Entscheidung: [Text, Ziel, { cond, check, fx }] */
const ways = (node, list) => list.map(([text, to, more = {}], i) => ({ id: `${node}_${i + 1}`, text, to, cond: [], check: null, fx: [], ...more }));

function story() {
  const nodes = {};
  const node = (id, col, row, data, list = []) => {
    nodes[id] = newNode({ id, x: col * 300, y: row * 230, ...data, choices: ways(id, list) });
  };

  node('start', 0, 1, {
    title: 'Nacht im Schiefen Krug', scene: 'krug', amb: 'tavern', art: 'gi:beer-stein',
    text: `Der Regen hat euch in den **Schiefen Krug** getrieben, das einzige Licht weit und breit. Kurz nach Mitternacht hört ihr es: eine Glocke. Drei dumpfe Schläge – dabei hat Krähenfurt seit hundert Jahren keinen Kirchturm mehr.

Oben schreit die Wirtin. Die Haustür steht offen. **Lenes Bett ist leer.**`,
    gm: `**Einstieg (ca. 30 Min.)** Jede Person wählt im Reiter „Figuren“ eine Heldin oder einen Helden.
Stelle Hedda, Anselm und Müller Reth vor. Die Gruppe darf alle drei ausfragen – getippt, per Stimme (KI) oder du spielst sie selbst.
Wird zu lange geredet: noch einmal die Glocke läuten (Sounds).`,
    fx: [sfx('bell'), set('hinweise', 0), set('vertrauen', 0)],
  }, [
    ['Die verzweifelte Wirtin befragen', 'hedda'],
    ['Dem alten Totengräber ein Bier ausgeben', 'anselm', { fx: [v('vertrauen', 1)] }],
    ['Den Müller zur Rede stellen', 'reth'],
    ['Sofort ins Moor aufbrechen', 'moorweg'],
  ]);

  node('hedda', 1, 0, {
    title: 'Heddas Bitte', scene: 'krug', art: 'gi:woman-elf-face',
    text: `Hedda presst euch ein **silbernes Glöckchen** in die Hand. „Das hat sie nie abgelegt. Nie! Und heute lag es auf der Schwelle.“

Dann legt sie ein Blatt auf den Tisch: Lene hat etwas gemalt.`,
    gm: 'Die Zeichnung geht automatisch an alle, das Glöckchen ins Inventar. Lass die Gruppe das Bild deuten: drei Weiden, eine Glocke ohne Klöppel.',
    fx: [give('zeichnung'), { t: 'item', name: 'Lenes Silberglöckchen', art: 'gi:ringing-bell' }, v('hinweise', 1)],
  }, [
    ['Lenes Kammer durchsuchen', 'kammer', { check: probe('1d20+@vertrauen', 8, 'anselm') }],
    ['Mit dem Totengräber reden', 'anselm'],
    ['Zum Müller gehen', 'reth'],
    ['Genug geredet: ins Moor!', 'moorweg'],
  ]);

  node('kammer', 2, 0, {
    title: 'Lenes Kammer', kind: 'secret', scene: 'krug', art: 'gi:secret-book',
    text: `Nasse Fußabdrücke führen vom Fenster zum Bett – kleine und **größere**. Unter dem Kissen steckt eine herausgerissene Seite aus der alten Kirchenchronik.`,
    gm: 'Wer die Seite liest, kennt den Namen Mathilda Sorn. Das ist der Schlüssel für das gute Ende.',
    fx: [give('chronik'), set('name_bekannt', 1), v('hinweise', 1), sfx('page')],
  }, [
    ['Den Totengräber mit der Seite konfrontieren', 'lied', { fx: [v('vertrauen', 1)] }],
    ['Zum Müller gehen', 'reth'],
    ['Aufbrechen ins Moor', 'moorweg'],
  ]);

  node('anselm', 1, 1, {
    title: 'Der Totengräber', scene: 'krug', art: 'gi:hooded-figure',
    text: `Anselm Grau dreht seinen Krug im Kreis. „Eine Glocke, sagt ihr? Ich hab nichts gehört.“ Seine Hände zittern so sehr, dass das Bier überschwappt.`,
    gm: 'Lass die Gruppe mit ihm reden. Ehrliche Hilfe oder das Glöckchen lösen seine Zunge. Drohungen verschließen ihn.',
  }, [
    ['Ihm ehrlich eure Hilfe anbieten', 'lied', { check: probe('1d20+@vertrauen+@hinweise', 10, 'schweigt') }],
    ['Ihm das Silberglöckchen zeigen', 'lied', { cond: [when('hinweise', '>=', 1)] }],
    ['Ihn unter Druck setzen', 'schweigt', { fx: [v('vertrauen', -1)] }],
    ['Lieber den Müller fragen', 'reth'],
  ]);

  node('lied', 2, 1, {
    title: 'Das Lied der Wäscherinnen', scene: 'krug', art: 'gi:sing',
    text: `Der Alte schließt die Augen und singt, brüchig und schief. Dann flüstert er: „Mathilda hieß sie. Und mein Großvater hat das Seil geknotet.“`,
    gm: 'Jetzt kennt die Gruppe das Versteck des Klöppels (drei Weiden) und den Namen.',
    fx: [give('lied'), set('lied', 1), set('name_bekannt', 1), v('hinweise', 1), v('vertrauen', 1)],
  }, [
    ['Zum Müller gehen', 'reth'],
    ['Ins Moor aufbrechen', 'moorweg'],
  ]);

  node('schweigt', 2, 2, {
    title: 'Anselm schweigt', scene: 'krug', art: 'gi:mute',
    text: `„Grabt nicht, was nicht gefunden werden will.“ Er wirft eine Münze auf den Tisch und schlurft hinaus in den Regen. In der Tür murmelt er noch: „…die Weiden weinen heut laut.“`,
    gm: 'Kein Sackgassen-Moment: Die Gruppe kann ihm folgen, den Müller prüfen oder einfach losziehen.',
  }, [
    ['Dem Alten heimlich folgen', 'lied', { check: probe('1d20', 11, 'moorweg') }],
    ['Zum Müller gehen', 'reth'],
    ['Ins Moor aufbrechen', 'moorweg'],
  ]);

  node('reth', 1, 2, {
    title: 'Der Müller', scene: 'krug', art: 'gi:windmill',
    text: `„Die Kleine? Die hab ich doch vorhin gesehen – auf der Landstraße nach Erlau!“ Korbinian Reth lacht zu laut. An seinen Stiefeln klebt frischer, **schwarzer Moorschlamm**.`,
    gm: 'Er lügt. Wer nachbohrt (oder Beweise hat), bringt ihn zum Reden. Wer ihm glaubt, verliert kostbare Zeit.',
  }, [
    ['Auf den Schlamm an seinen Stiefeln zeigen', 'gestehen', { check: probe('1d20+@hinweise', 10, 'luege') }],
    ['Ihm glauben und die Landstraße absuchen', 'luege'],
    ['So tun als ob – und ihm heimlich folgen', 'spur', { check: probe('1d20', 9, 'moorweg') }],
    ['Ihn stehen lassen und ins Moor gehen', 'moorweg'],
  ]);

  node('gestehen', 2, 3, {
    title: 'Das Geständnis', scene: 'krug', art: 'gi:despair',
    text: `Reth sackt auf die Bank. „Sie hat meinen Jonas im Fieber gehalten. Sie sagte, *bring mir Gesellschaft, dann lass ich ihn*.“ Aus seiner Tasche fällt ein Zettel.

„Die Kleine schläft in der **versunkenen Kapelle**. Ich führ euch hin.“`,
    gm: 'Moralische Frage für die Runde: Was passiert mit Reth? Und mit Jonas? Lass sie streiten.',
    fx: [give('zettel'), v('hinweise', 2), set('reth_gesteht', 1)],
  }, [
    ['Reth als Führer mitnehmen', 'moorweg', { fx: [set('reth_hilft', 1), v('vertrauen', 1)] }],
    ['Ihn einsperren und allein gehen', 'moorweg'],
  ]);

  node('luege', 2, 4, {
    title: 'Die falsche Fährte', art: 'gi:despair',
    text: `Zwei Stunden im Regen auf der leeren Landstraße. Keine Spur, kein Abdruck. Dann läutet die Glocke wieder – **lauter**, und aus der anderen Richtung: aus dem Moor.`,
    gm: 'Die Nacht wird knapp. Erzähle, dass das Läuten jetzt drängender klingt. Jede Heldin, jeder Held verliert 1 Lebenspunkt durch Kälte.',
    fx: [set('zeit_verloren', 1), sfx('bell')],
  }, [
    ['Umkehren und ins Moor', 'moorweg'],
  ]);

  node('spur', 3, 3, {
    title: 'Die Spur des Müllers', scene: 'moor', amb: 'night', art: 'gi:footsteps',
    text: `Aus dem Schilf seht ihr Reth mit einer Blendlaterne. Vor ihm her tappt barfuß ein Schlafwandler. Am Fuß dreier alter **Weiden** bleibt er stehen und murmelt: „Das ist die letzte. Versprochen.“`,
    gm: 'Wer ihn stellt, bekommt das Geständnis. Wer unbemerkt bleibt, entdeckt das Versteck zwischen den Wurzeln.',
    fx: [v('hinweise', 1), set('lied', 1), sfx('owl')],
  }, [
    ['Ihn stellen', 'gestehen'],
    ['Warten, bis er fort ist, und die Weiden untersuchen', 'weiden'],
  ]);

  node('moorweg', 4, 1, {
    title: 'Das Krähenmoor', scene: 'moor', amb: 'night', art: 'gi:swamp',
    text: `Der Nebel steht hüfthoch. Schwarzes Wasser gluckst links und rechts des Knüppeldamms. Weit draußen tanzen **blasse Lichter**, und unter allem, ganz leise, singt jemand.`,
    gm: `**Mittelteil (ca. 45 Min.)** Karte „Das Krähenmoor“ ist aktiv, Nebel deckt sich beim Laufen auf.
Die Weiden stehen im Nordosten. Ohne das Lied findet man sie nicht gezielt.`,
    fx: [sfx('wolf')],
  }, [
    ['Dem Läuten folgen', 'kapelle', { check: probe('1d20', 10, 'morast') }],
    ['Zu den drei weinenden Weiden suchen', 'weiden', { cond: [when('lied', '=', 1)] }],
    ['Den tanzenden Lichtern folgen', 'morast'],
    ['Sich vom Müller führen lassen', 'weiden', { cond: [when('reth_hilft', '=', 1)] }],
  ]);

  node('morast', 5, 2, {
    title: 'Hände im Morast', kind: 'fight', scene: 'moor', amb: 'battle', art: 'gi:shambling-zombie',
    text: `Der Boden gibt nach. Aus dem Schlamm greifen Hände, dann Schultern, dann Gesichter mit geschlossenen Augen. Die **Schlafwandler von einst** wollen euch zu sich ziehen.`,
    gm: 'Kampf: die drei Moorgänger auf der Karte sichtbar machen, Reiter „Kampf“ → starten. Das Silberglöckchen lässt sie eine Runde zurückweichen.',
    fx: [sfx('splash'), sfx('roar')],
  }, [
    ['Freikämpfen und dem Läuten nach', 'kapelle'],
    ['Zu den Weiden fliehen', 'weiden', { check: probe('1d20', 11, 'kapelle') }],
  ]);

  node('weiden', 5, 0, {
    title: 'Die drei Weiden', kind: 'secret', scene: 'moor', amb: 'wind', art: 'gi:willow-tree',
    text: `Drei Weiden, so alt wie das Dorf. Ihre Zweige streifen das Wasser, als weinten sie. Zwischen den Wurzeln schimmert etwas aus **Eisen**.`,
    gm: 'Der Klöppel ist schwer – nur mit den Händen bergen, wie es im Lied heißt. Mit ihm ist das beste Ende möglich.',
  }, [
    ['Den Klöppel aus den Wurzeln bergen', 'kapelle', { check: probe('1d20+@hinweise', 9, 'morast'), fx: [set('kloeppel', 1), sfx('chest'), { t: 'item', name: 'Eiserner Klöppel', art: 'gi:flanged-mace' }] }],
    ['Liegen lassen und weiter zur Kapelle', 'kapelle'],
  ]);

  node('kapelle', 6, 1, {
    title: 'Die versunkene Kapelle', scene: 'gruft', amb: 'cave', art: 'gi:church',
    text: `Aus dem Moor ragt der Rest eines Dachs. Darunter führen glitschige Stufen hinab. Es riecht nach Moder und kaltem Metall, und irgendwo unten **atmet ein Kind** ruhig im Schlaf.`,
    gm: '**Finale (ca. 45 Min.)** Lass die Gruppe die Kapelle erkunden. Die Wächter warten im Beinhaus.',
    fx: [sfx('door'), sfx('heartbeat')],
  }, [
    ['Tiefer hinein', 'beinhaus'],
  ]);

  node('beinhaus', 7, 1, {
    title: 'Die ertrunkenen Wächter', kind: 'choice', scene: 'gruft', art: 'gi:raise-zombie',
    text: `Zwischen aufgeschichteten Knochen erheben sich zwei Gestalten in verrosteten Helmen. Wasser läuft aus ihren Visieren. Sie versperren den Weg.`,
    gm: 'Die Wächter auf der Karte sichtbar machen.',
  }, [
    ['Den Namen „Mathilda“ rufen', 'finale', { cond: [when('name_bekannt', '=', 1)], fx: [log('Die Wächter halten inne, verneigen sich und zerfallen zu Schlamm.')] }],
    ['Sich vorbeischleichen', 'finale', { check: probe('1d20', 12, 'waechterkampf') }],
    ['Angreifen', 'waechterkampf'],
  ]);

  node('waechterkampf', 7, 2, {
    title: 'Kampf zwischen den Knochen', kind: 'fight', scene: 'gruft', amb: 'battle', art: 'gi:crossed-swords',
    text: 'Rostiges Eisen kreischt. Die Wächter kennen keine Angst und keinen Schmerz.',
    gm: 'Kampf mit den zwei Ertrunkenen Wächtern. Geht es schlecht: Sie weichen zurück, sobald jemand verletzt am Boden liegt.',
    fx: [sfx('sword')],
  }, [
    ['Die Wächter sind besiegt', 'finale'],
  ]);

  node('finale', 8, 1, {
    title: 'Die Glockenkammer', kind: 'choice', scene: 'gruft', amb: 'horror', art: 'gi:floating-ghost',
    text: `Im knietiefen Wasser hängt die Glocke. Davor sitzt eine Frau mit endlos nassem Haar und kämmt **Lene**, die in ihrem Schoß schläft.

Ohne aufzusehen fragt sie: „Kommt ihr, um mich noch einmal zu versenken?“`,
    gm: `Mathilda und Lene auf der Karte sichtbar machen, Mathilda für Spieler freigeben – dann kann die Gruppe mit ihr sprechen.
Nimm dir Zeit. Was die Gruppe gesammelt hat: Hinweise {hinweise}, Name bekannt {name_bekannt}, Klöppel {kloeppel}.`,
    fx: [sfx('bell')],
  }, [
    ['Den Klöppel einhängen und ihren Namen sprechen', 'stille', { cond: [when('kloeppel', '=', 1), when('name_bekannt', '=', 1)] }],
    ['Laut bekennen, was das Dorf ihr angetan hat', 'gerecht', { cond: [when('name_bekannt', '=', 1)], check: probe('1d20+@hinweise', 12, 'zorn') }],
    ['Die Glocke zerschlagen', 'scherben', { check: probe('1d20+@hinweise', 15, 'zorn') }],
    ['Die Frau angreifen', 'zorn'],
    ['An Lenes Stelle bei ihr bleiben', 'opfer'],
  ]);

  node('zorn', 9, 2, {
    title: 'Der Zorn der Ertrunkenen', kind: 'fight', scene: 'gruft', amb: 'battle', art: 'gi:wave-crest',
    text: `Ihr Haar wird zur Flut. Das Wasser steigt bis zur Hüfte, dann bis zur Brust. „**Dann ertrinkt mit mir!**“`,
    gm: 'Kampf gegen die Frau (30 LP, Angriff 1W20+4, Schaden 1W6). Jede Runde steigt das Wasser. Spätestens nach 4 Runden muss die Gruppe sich entscheiden.',
    fx: [sfx('thunder'), sfx('scream')],
  }, [
    ['Die Glocke in der Flut zerschmettern', 'scherben'],
    ['Lene packen und fliehen', 'scherben', { check: probe('1d20', 11, 'verloren') }],
    ['Jemand bleibt zurück, damit die anderen leben', 'opfer'],
  ]);

  node('stille', 10, -1, {
    title: 'Ende: Stille über dem Moor', kind: 'end', scene: 'gruft', art: 'gi:ringing-bell',
    text: `Die Glocke läutet, klar und hell, zum ersten Mal seit hundert Jahren. „**Mathilda**“, sagt ihr, und die Frau hebt den Kopf. Sie lächelt, wird durchsichtig wie Morgennebel und ist fort.

Lene schlägt die Augen auf. In Krähenfurt wachen drei Schlafende auf, und ein Junge namens Jonas verlangt Frühstück.`,
    gm: 'Bestes Ende. Frag die Runde zum Abschluss: Was schreibt ihr auf ihren Grabstein?',
    fx: [sfx('levelup'), { t: 'amb', id: 'forest' }],
  });

  node('gerecht', 10, 0, {
    title: 'Ende: Ein Name auf dem Stein', kind: 'end', scene: 'gruft', art: 'gi:tombstone',
    text: `Ihr sprecht alles aus: das Fieber, das Seil, die Lüge. Die Frau hört zu, lange. Dann gibt sie euch das Kind in die Arme. „Schreibt es auf. **Alles.**“

Am Sonntag steht ganz Krähenfurt am Moor und setzt einen Stein. Nachts ist es still – meistens.`,
    gm: 'Gutes Ende mit Haken für eine Fortsetzung: In Neumondnächten läutet es noch einmal ganz leise.',
    fx: [sfx('success')],
  });

  node('scherben', 10, 1, {
    title: 'Ende: Bittere Rettung', kind: 'end', scene: 'gruft', art: 'gi:broken-shield',
    text: `Die Glocke birst. Der Schrei, der folgt, reißt Putz von den Wänden – dann ist nur noch Wasser da, das träge gurgelt. Lene lebt.

Doch wenn sie groß ist, wird sie manchmal am offenen Fenster stehen und ein Lied summen, das ihr niemand beigebracht hat.`,
    gm: 'Lene ist gerettet, Mathilda nicht erlöst.',
    fx: [sfx('glass')],
  });

  node('opfer', 10, 2, {
    title: 'Ende: Das Opfer', kind: 'end', scene: 'gruft', art: 'gi:two-shadows',
    text: `Eine oder einer von euch setzt sich neben sie ins kalte Wasser. Lene erwacht. Die anderen tragen sie hinaus und blicken nicht zurück.

Seit jener Nacht läutet es nicht mehr. Aber man hört **zwei Stimmen** im Moor, die sich leise unterhalten.`,
    gm: 'Die Gruppe entscheidet, wer bleibt. Gib dieser Figur das letzte Wort.',
    fx: [sfx('heartbeat')],
  });

  node('verloren', 10, 3, {
    title: 'Ende: Die vierte Nacht', kind: 'end', scene: 'gruft', art: 'gi:despair',
    text: `Ihr kommt ohne Lene an die Oberfläche. Hedda steht mit der Laterne am Ufer und fragt nicht. In der nächsten Nacht läutet die Glocke wieder – und diesmal steht **ihr** auf, mit geschlossenen Augen.`,
    gm: 'Düsteres Ende. Wenn die Gruppe mag: Eine zweite Sitzung beginnt hier, die Helden wachen im Moor auf.',
    fx: [sfx('fail')],
  });

  return { nodes, start: 'start', current: '', shown: false, vars: { hinweise: 0, vertrauen: 0, lied: 0, name_bekannt: 0, kloeppel: 0, reth_hilft: 0 }, trail: [], votes: {} };
}

/* ───────────── Kampagne ───────────── */

export function demoCampaign() {
  const chars = Object.fromEntries([...HEROES(), ...NPCS(), ...MONSTERS()].map((c) => [c.id, c]));
  const list = scenes(chars);
  const handouts = Object.fromEntries(HANDOUTS.map(([id, title, art, text], i) => [id, { id, title, text, art, to: 'none', n: i + 1 }]));
  const board = Object.fromEntries([
    ['Die Glocke', 'gi:ringing-bell', 'bell'], ['Donner', 'gi:lightning-storm', 'thunder'], ['Wolf', 'gi:wolf-howl', 'wolf'], ['Eule', 'gi:owl', 'owl'],
    ['Platschen', 'gi:splash', 'splash'], ['Herzschlag', 'gi:bleeding-heart', 'heartbeat'], ['Schrei', 'gi:screaming', 'scream'], ['Tür', 'gi:wooden-door', 'door'], ['Erfolg', 'gi:check-mark', 'success'],
  ].map(([name, icon, id], i) => [`b${i + 1}`, { id: `b${i + 1}`, name, icon, sfx: id, asset: '', vol: 1, n: i + 1 }]));

  return newCampaign({
    name: 'Die Glocke im Krähenmoor',
    system: SYSTEMS.find((s) => s.id === 'einfach'),
    chars,
    scenes: Object.fromEntries(list.map((s) => [s.id, s])),
    scene: 'krug',
    story: story(),
    handouts,
    board,
    notes: {
      leitfaden: {
        id: 'leitfaden', n: 1, title: 'So leitest du den Abend',
        text: `**Dauer:** 2–3 Stunden, 2–4 Spieler.

1. Spieler wählen im Reiter „Figuren“ eine vorbereitete Figur.
2. Reiter „Story“ → **Abenteuer beginnen**, dann **Story-Karte zeigen**.
3. Lies den Text vor, spiele die Figuren, lass abstimmen und wähle dann die Entscheidung.
4. Proben: Lass die Helden selbst würfeln (Ziel wie angezeigt) und klicke „Gelingt“/„Scheitert“ – oder lass die App würfeln.
5. Am Ende: Reiter „Story“ → Journal.`,
      },
    },
    journal: {
      prolog: {
        id: 'prolog', n: 1, at: Date.now(), until: 0, shared: true, title: 'Prolog',
        text: 'Ihr seid Reisende, die der Herbstregen nach **Krähenfurt** getrieben hat, ein kleines Dorf am Rand des Moors. Im *Schiefen Krug* gibt es Suppe, Bier und ein warmes Feuer. Die Leute hier schauen oft zum Fenster.',
      },
    },
  });
}
