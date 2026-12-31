# VEVOR Smart3: komunikační protokol

Stav: 30. 12. 2026. U každé části je uvedeno, odkud ji víme:

- **[záznam]**: odposlech USB při řezu čtverce a kruhu z ExactCutu na Smart3
- **[test]**: odpověď Smart3 na náš skript
- **[popis]**: převzato z cizího popisu, na Smart3 neověřeno

## USB

- Zařízení `045b:5310`, `SMART-3`, obousměrná tiskárna. V Linuxu `/dev/usb/lp0`. [test]
- EP `0x02` zápis, EP `0x81` čtení, pakety po 64 B. [záznam]
- Příkazy se posílají jako holý text, bez JSON a kontrolního součtu. [záznam]
- ExactCut posílá bloky do 64 B a dělí je vždy na konci příkazu. [záznam]

### Průběh úlohy [záznam]

1. Počítač: `setmat:1;JS12192,12192;`
2. Plotr: `TB42:LOADSUCCESS;` (odpověděl do 1 ms)
3. Počítač pošle celou úlohu, žádné další dotazy ani potvrzení nejsou:

```
IN;
SP1;FS180;VS300;
PU40,40;PD41,41;PD40,40;PD40,70;     krátký zářez, natočí nůž do směru +y
PU60,50; ... PD150,40;               čtverec
PU2722,41; ... PD2801,43;            kruh
PU0,0;SP2;PU0,0;PG;                  konec
```

Když plotr nestíhá, sám pozdrží příjem dalších bloků.

Stejnou úlohu poslanou z Linuxu přes `/dev/usb/lp0` (`ctverec_usb.py`, síla 180, rychlost 100) plotr vyřízl. [test]

Samotné `TB42;` ani `setmat:1;TB42;` bez `JS` odpověď nevyvolaly. [test]

## Příkazy

| Příkaz | Význam | Zdroj |
|---|---|---|
| `setmat:1;` | materiál | záznam |
| `JS<š>,<v>;` | pracovní plocha v jednotkách | záznam |
| `IN;` | inicializace | záznam |
| `SP1;` | nůž, pravý držák | záznam |
| `SP2;` | nástroj v levém držáku (rýha, tužka) | záznam, test |
| `FS<n>;` | přítlak v gramech | záznam |
| `VS<n>;` | rychlost, zřejmě mm/s | záznam, jednotka neověřena |
| `PU<x>,<y>;` | přejezd se zvednutým nožem | záznam |
| `PD<x>,<y>;` | řez | záznam |
| `PG;` | konec úlohy | záznam |
| `TB66;` | konec nebo zrušení úlohy přes Bluetooth | popis |

## Souřadnice [záznam]

- 40 jednotek = 1 mm. Čtverec 40 mm má v datech stranu 1600.
- 12192 jednotek = 304,8 mm = 12 palců.
- ExactCut posunul kresbu o 1 mm od počátku. [záznam]
- Počátek je v levém horním rohu mřížky podložky (značka 0 u pruhu VEVOR), X roste doprava, Y dolů od pruhu. Je to stejné jako v SVG, nic se nezrcadlí. [test, podle fotky čtverce 10 až 50 mm]

## Kompenzace nože [záznam]

- Posun ostří 10 jednotek = **0,25 mm** (hodnota ExactCutu).
- V rohu osa přejede o 0,25 mm a opíše oblouk se středem v rohu.
- V obloucích je osa posunutá podle tečny.
- Uzavřený tvar se přejíždí přes začátek o **2 mm**.
- Nůž se před prvním tvarem natočí krátkým zářezem u počátku.

Naše zkouška 16 čtverců (papír, rychlost 100): nejostřejší rohy má posun **0,40 mm**. Do 0,30 jsou rohy zaoblené, od 0,50 mají přetažené špičky. Síla 180 papír prořízla, 150 nechala jen slabé stopy. [test]

Vlastní výpočet: `osa = špička + d · směr řezu`.

## Levý držák [test]

Po `SP2;` jede levý nástroj a plotr si rozestup držáků dopočítá sám. Čtverec orýhovaný vlevo sedí v čtverci vyříznutém vpravo, okraj 5 mm vyšel podle pravítka všude. Papír, který nůž řeže silou 180, se dobře ohýbá po rýze silou 300, 180 bylo málo.

## Bluetooth [test]

- Klasický Bluetooth, RFCOMM kanál 1.
- Zpráva: kompaktní JSON s počítadlem `cseq`, pak CRC-16/X25 velkými hexa číslicemi a CRLF.
- `handshake` vrátil `model: maker-1`, `knife_count: 1`, `auto_adjustment: true`.
- `pltCommand` s `SP1;FS180;` a `JS12192,12192;` plotr přijal.

### Průběh úlohy [test]

Zkouška `--zkouska-bt` z Linuxu 30. 12. 2026: řez i rýha prošly, rýha sedí uprostřed kartiček a `VS` platí i přes Bluetooth (kartička rychlostí 200 jela znatelně rychleji než rychlostí 20). Po zastavení uprostřed úlohy hrot odjel a zaparkoval.

1. `handshake`, při spojení jednou
2. `pltCommand` s nástrojem a silou, pak `pltCommand` s `JS12192,12192;`
3. `pltFile` s `index` od 0, `total` a `data`: nejvýš 30 příkazů oddělených středníkem, další části středníkem začínají. `SP`, `FS` a `VS` jsou přímo v datech, `IN` a `PG` ne.
4. `pltCommand` s `TB66;`. Co má plotr v paměti, ještě dojede.
5. `bye`

Plotr každou zprávu potvrdí stejným `cseq`. Odpověď typu `crc` znamená špatný součet a zpráva se pošle znovu. Smart3 nemá tlačítko Start, řezat začne hned po prvních datech.

### Nečinné spojení [test]

31. 12. 2026: spojení v nečinnosti spadlo a plotr pak nové spojení přijal, ale na `handshake` mlčel. Pomohlo ho vypnout a zapnout. Program proto v klidu posílá každých 5 s dotaz `queryMaterial` a při opakovaném pokusu nejdřív `bye`. Jestli to na plotru stačí, se ještě ověřuje.

## Zbývá zjistit

- Jestli plotr po odpojení Bluetooth dojede, co má v paměti.
- Jednotka `VS` a co znamenají jiné hodnoty `setmat`.
- Proč se druhá úloha (kočka) v ExactCutu zasekla po `TB42:LOADSUCCESS;`.
