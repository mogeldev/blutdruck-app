use anyhow::Result;
use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use kern::{
    Art, Eintrag, Messung, Schnitt, csv,
    db::{Db, Importiert},
    pdf,
};
use rusqlite::{Connection, MAIN_DB};

fn zeit() -> NaiveDateTime {
    "2026-01-02T08:30:00".parse().unwrap()
}

fn messung(sys: u16, dia: u16, notiz: Option<&str>) -> Eintrag {
    Eintrag {
        id: None,
        zeitpunkt: zeit(),
        art: Art::Messung(Messung {
            sys,
            dia,
            puls: Some(60),
        }),
        notiz: notiz.map(Into::into),
    }
}

fn db() -> Db {
    Db::oeffnen(":memory:".as_ref()).unwrap()
}

fn importiert(neu: usize, uebersprungen: usize) -> Importiert {
    Importiert { neu, uebersprungen }
}

#[test]
fn csv_behaelt_sonderzeichen_und_entschaerft_formeln() -> Result<()> {
    let mut formel = messung(130, 85, Some("=SUMME(A1)"));
    formel.zeitpunkt += TimeDelta::hours(1);
    let tablette = Eintrag {
        zeitpunkt: zeit() + TimeDelta::hours(2),
        art: Art::Einnahme {
            medikament: Some("Amlodipin 5 mg".into()),
        },
        ..messung(120, 80, None)
    };
    let eintraege = [
        messung(120, 80, Some("Kopf; \"wehe\"\nzweite Zeile")),
        formel,
        tablette,
    ];

    let datei = csv::schreiben(&eintraege)?;
    assert!(str::from_utf8(&datei)?.contains("'=SUMME(A1)"));
    assert_eq!(csv::lesen(&datei)?, eintraege);
    Ok(())
}

#[test]
fn csv_mit_komma_und_semikolon_in_der_notiz() -> Result<()> {
    let datei = b"typ,datum,uhrzeit,sys,dia,puls,medikament,notiz\nmessung,2026-01-02,08:30,120,80,60,,\"a;b\"\n";
    assert_eq!(csv::lesen(datei)?, [messung(120, 80, Some("a;b"))]);
    Ok(())
}

#[test]
fn csv_datumsformate() {
    let lesen = |datum| {
        csv::lesen(format!("typ;datum;uhrzeit\ntablette;{datum};8:30\n").as_bytes())
            .map(|e| e[0].zeitpunkt)
    };
    for datum in ["2026-01-02", "02.01.2026", "2.1.2026", "02.01.26"] {
        assert_eq!(lesen(datum).unwrap(), zeit(), "{datum}");
    }
    for datum in ["", "26-01-02", "31.02.2026", "02.01.202"] {
        assert!(lesen(datum).is_err(), "{datum}");
    }
}

#[test]
fn csv_ausserhalb_des_bereichs_wird_abgelehnt() {
    let datei = b"typ;datum;uhrzeit;sys;dia;puls\nmessung;2026-01-02;08:30;0;80;60\n";
    let fehler = format!("{:#}", csv::lesen(datei).unwrap_err());
    assert_eq!(fehler, "Zeile 2: Werte ausserhalb des gültigen Bereichs.");
}

#[test]
fn speichern_aendern_loeschen() -> Result<()> {
    let db = db();
    db.speichern(&messung(120, 80, Some("  ")))?;
    let mut e = db.alle()?.remove(0);
    assert_eq!(e.notiz, None);

    e.notiz = Some("neu".into());
    db.speichern(&e)?;
    assert_eq!(db.alle()?, [e.clone()]);

    assert!(db.speichern(&messung(0, 80, None)).is_err());
    db.loeschen(&e)?;
    assert_eq!(db.alle()?, []);
    Ok(())
}

#[test]
fn zweiter_import_fuegt_nichts_hinzu() -> Result<()> {
    let mut quelle = db();
    quelle.speichern(&messung(120, 80, None))?;
    let dateien = [csv::schreiben(&quelle.alle()?)?, quelle.exportieren()?];
    for datei in dateien {
        let mut ziel = db();
        assert_eq!(ziel.importieren(&datei)?, importiert(1, 0));
        assert_eq!(ziel.importieren(&datei)?, importiert(0, 1));
    }
    assert!(quelle.importieren(b"irgendwas").is_err());
    Ok(())
}

#[test]
fn datenbank_import_ueberspringt_ungueltige_zeilen() -> Result<()> {
    let mut fremd = Connection::open_in_memory()?;
    fremd.execute_batch(
        "CREATE TABLE messung (id INTEGER PRIMARY KEY, zeitpunkt TEXT, sys, dia, puls, notiz);
         INSERT INTO messung (zeitpunkt, sys, dia, puls) VALUES
             ('2026-01-02T08:30:00', 120, 80, 60),
             ('2026-01-02 09:00',    120, 80, 60),
             ('2026-99-99T99:99:99', 120, 80, 60),
             ('2026-01-02T10:00:00', 'viel', 80, 60),
             ('2026-01-02T11:00:00', 0, 80, 60);",
    )?;
    let mut db = db();
    assert_eq!(
        db.importieren(&fremd.serialize(MAIN_DB)?)?,
        importiert(1, 4)
    );
    assert_eq!(db.alle()?.len(), 1);
    Ok(())
}

#[test]
fn schnitt_rundet_kaufmaennisch() {
    let m = |sys, puls| Messung { sys, dia: 80, puls };
    let s = Schnitt::aus(&[m(120, None), m(121, Some(60))]).unwrap();
    assert_eq!((s.sys, s.dia, s.puls), (121, 80, Some(60)));
    assert_eq!(Schnitt::aus(&[]), None);
}

#[test]
fn stufen_an_den_grenzwerten() {
    let stufe = |sys, dia| {
        Messung {
            sys,
            dia,
            puls: None,
        }
        .stufe()
    };
    assert_eq!(
        [
            stufe(129, 84),
            stufe(130, 80),
            stufe(120, 90),
            stufe(160, 80)
        ],
        [0, 1, 2, 3]
    );
}

#[test]
fn pdf_mit_keinem_einem_und_vielen_eintraegen() -> Result<()> {
    let heute = NaiveDate::from_ymd_opt(2026, 3, 31).unwrap();
    let viele: Vec<_> = (0..200)
        .map(|i| {
            let mut e = messung(110 + i % 60, 70 + i % 40, None);
            e.zeitpunkt += TimeDelta::hours(10 * i64::from(i));
            match i % 5 {
                0 => {
                    e.art = Art::Einnahme {
                        medikament: Some("Amlodipin 5 mg".into()),
                    }
                }
                1 => e.notiz = Some("nach dem Aufstehen, linker Arm, ".repeat(5)),
                _ => {}
            }
            e
        })
        .collect();
    for (name, eintraege, seiten) in [
        ("leer", &viele[..0], 1),
        ("eins", &viele[1..2], 1),
        ("viele", &viele[..], 6),
    ] {
        let datei = pdf::bericht(eintraege, None, heute)?;
        // zum Anschauen: target/tmp/bericht-*.pdf
        std::fs::write(
            format!("{}/bericht-{name}.pdf", env!("CARGO_TARGET_TMPDIR")),
            &datei,
        )?;
        let anzahl = datei.windows(10).filter(|w| w == b"/Type/Page").count() - 1; // ohne /Pages
        assert_eq!(anzahl, seiten, "{name}");
    }
    Ok(())
}
