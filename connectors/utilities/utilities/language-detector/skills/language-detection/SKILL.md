---
name: language-detection
description: "How to use the language-detector connector: find which language a text is written in, offline, as ranked languages with calibrated probabilities, for one text or up to 500 at once, with worked request/response examples for detectLanguage and detectBatch. Use before translating, routing or filtering text by language through mesher, or when a workflow branches on a message's language."
---

# Language detection

| You want | Call | Read from the answer |
|---|---|---|
| The language of a text | `detectLanguage` with `text` | `languages[0].code`, `reliable` |
| How sure that is, and what else it could be | the same | `languages[].probability` |
| To choose among a few languages | either tool with `languages` | `languages[0]` |
| The language of many texts | `detectBatch` with `texts` | `results[].languages[0]` |
| How many texts are in each language | the same | `counts[]` |
| The languages of a mixed document | `detectBatch` with its paragraphs | `counts[]`, `results[]` |

- **Probabilities.** They run from 0 to 1 and add up to 1 over every language
  considered, so the ones listed may add up to less. They are calibrated on
  sentences the fit never saw: a language given 0.65 was right 62% of the
  time, one given 0.85 83%, one given 0.98 98%. Languages that round to 0
  are left out.
- **`reliable`** is true from 0.9. When it is false, look at the next
  languages, ask, or give more text, rather than act on the first one.
- **Short texts are hard.** In those tests the first language was right for
  about 74% of texts under 20 characters, 82% from 20 to 39, 93% from 40 to 79
  and 97% beyond. The languages often confused are close ones: Danish and
  Norwegian, Czech and Slovak, Croatian and Slovenian, Spanish, Portuguese
  and Catalan, Indonesian and Javanese, Russian, Bulgarian and Macedonian.
- **Name the possible languages when you know them.** `languages: ["en",
  "de"]` ranks only those, and the probabilities become shares among them:
  with a wrong list even the best is wrong, and with one language it is
  always 1. Codes (`de`, `deu`), tags (`pt-BR`) and English names all work.
- **One language per text.** The script most letters are in decides which
  languages are considered, so a Russian text with some English is Russian.
  Split a mixed document into paragraphs and use `detectBatch`.
- **Unknown languages.** A text in a language not listed below is given the
  nearest one listed, sometimes with a high probability (Malay reads as
  Indonesian, Bosnian as Croatian). Serbian is known in Cyrillic only: in
  Latin letters it reads as Croatian. Chinese has one code, `zh`,
  simplified or traditional.
- **Chinese and Japanese.** A text of Han characters only is given Chinese
  0.95 and Japanese 0.05: a few words of Japanese may have no kana.
- **What is read.** The first 10,000 characters. Web and email addresses and
  @handles are ignored; strip HTML and code first, since their words count
  as text. A text with no letters answers no `languages` and no `script`.
- **Private.** Everything runs inside the connector, which asks for no network
  access.

## Languages

Afrikaans `af`, Akan `ak`, Amharic `am`, Arabic `ar`, Armenian `hy`, Azerbaijani `az`, Belarusian `be`, Bengali `bn`, Bulgarian `bg`, Burmese `my`, Catalan `ca`, Chinese `zh`, Croatian `hr`, Czech `cs`, Danish `da`, Dutch `nl`, English `en`, Esperanto `eo`, Estonian `et`, Finnish `fi`, French `fr`, Georgian `ka`, German `de`, Greek `el`, Gujarati `gu`, Hebrew `he`, Hindi `hi`, Hungarian `hu`, Indonesian `id`, Italian `it`, Japanese `ja`, Javanese `jv`, Kannada `kn`, Khmer `km`, Korean `ko`, Latin `la`, Latvian `lv`, Lithuanian `lt`, Macedonian `mk`, Malayalam `ml`, Marathi `mr`, Nepali `ne`, Norwegian Bokmål `nb`, Odia `or`, Persian `fa`, Polish `pl`, Portuguese `pt`, Punjabi `pa`, Romanian `ro`, Russian `ru`, Serbian `sr`, Shona `sn`, Sinhala `si`, Slovak `sk`, Slovenian `sl`, Spanish `es`, Swedish `sv`, Tagalog `tl`, Tamil `ta`, Telugu `te`, Thai `th`, Turkish `tr`, Turkmen `tk`, Ukrainian `uk`, Urdu `ur`, Uzbek `uz`, Vietnamese `vi`, Welsh `cy`, Yiddish `yi`, Zulu `zu`.

The script alone settles the ones that do not share theirs, such as Greek,
Thai or Korean.

## detectLanguage

A sentence, with every likely language ranked:

```json
{"text": "Toplantıyı yarın sabah saat ona aldık, lütfen takviminizi güncelleyin."}
```

answers

```json
{
  "languages": [
    {
      "code": "tr",
      "iso6393": "tur",
      "name": "Turkish",
      "probability": 0.862
    },
    {
      "code": "az",
      "iso6393": "aze",
      "name": "Azerbaijani",
      "probability": 0.138
    }
  ],
  "reliable": false,
  "script": "Latin"
}
```

A short text: several languages are close, so `reliable` is false:

```json
{"text": "Tak for hjælpen", "limit": 3}
```

answers

```json
{
  "languages": [
    {
      "code": "nb",
      "iso6393": "nob",
      "name": "Norwegian Bokmål",
      "probability": 0.549
    },
    {
      "code": "da",
      "iso6393": "dan",
      "name": "Danish",
      "probability": 0.448
    },
    {
      "code": "tr",
      "iso6393": "tur",
      "name": "Turkish",
      "probability": 0.001
    }
  ],
  "reliable": false,
  "script": "Latin"
}
```

The same text when it can only be one of a few languages:

```json
{"text": "Tak for hjælpen", "languages": ["en", "da", "de"]}
```

answers

```json
{
  "languages": [
    {
      "code": "da",
      "iso6393": "dan",
      "name": "Danish",
      "probability": 0.999
    },
    {
      "code": "en",
      "iso6393": "eng",
      "name": "English",
      "probability": 0.001
    }
  ],
  "reliable": true,
  "script": "Latin"
}
```

No words to go by:

```json
{"text": "12345 https://example.com"}
```

answers

```json
{
  "languages": [],
  "reliable": false
}
```

## detectBatch

Support messages, to route each to a team:

```json
{"texts": ["Where is my order? It should have arrived last week.", "Ich habe eine falsche Rechnung bekommen und möchte mein Geld zurück.", "注文した商品がまだ届いていません。", "Where can I change my delivery address?", "👍"]}
```

answers

```json
{
  "results": [
    {
      "index": 0,
      "languages": [
        {
          "code": "en",
          "iso6393": "eng",
          "name": "English",
          "probability": 1.0
        }
      ],
      "reliable": true,
      "script": "Latin"
    },
    {
      "index": 1,
      "languages": [
        {
          "code": "de",
          "iso6393": "deu",
          "name": "German",
          "probability": 1.0
        }
      ],
      "reliable": true,
      "script": "Latin"
    },
    {
      "index": 2,
      "languages": [
        {
          "code": "ja",
          "iso6393": "jpn",
          "name": "Japanese",
          "probability": 1.0
        }
      ],
      "reliable": true,
      "script": "Hiragana"
    },
    {
      "index": 3,
      "languages": [
        {
          "code": "en",
          "iso6393": "eng",
          "name": "English",
          "probability": 0.904
        }
      ],
      "reliable": true,
      "script": "Latin"
    },
    {
      "index": 4,
      "languages": [],
      "reliable": false
    }
  ],
  "counts": [
    {
      "code": "en",
      "name": "English",
      "count": 2
    },
    {
      "code": "de",
      "name": "German",
      "count": 1
    },
    {
      "code": "ja",
      "name": "Japanese",
      "count": 1
    }
  ],
  "unreliable": 0,
  "undetected": 1
}
```

Two candidates for each, of the languages a team handles:

```json
{"texts": ["Onde fica a estação de comboios?", "¿Dónde está la estación de tren?"], "languages": ["es", "pt"], "limit": 2}
```

answers

```json
{
  "results": [
    {
      "index": 0,
      "languages": [
        {
          "code": "pt",
          "iso6393": "por",
          "name": "Portuguese",
          "probability": 1.0
        }
      ],
      "reliable": true,
      "script": "Latin"
    },
    {
      "index": 1,
      "languages": [
        {
          "code": "es",
          "iso6393": "spa",
          "name": "Spanish",
          "probability": 1.0
        }
      ],
      "reliable": true,
      "script": "Latin"
    }
  ],
  "counts": [
    {
      "code": "es",
      "name": "Spanish",
      "count": 1
    },
    {
      "code": "pt",
      "name": "Portuguese",
      "count": 1
    }
  ],
  "unreliable": 0,
  "undetected": 0
}
```

## Licences

The connector is Apache-2.0; the MIT-licensed libraries it detects with are
credited in `references/licenses.md`.
