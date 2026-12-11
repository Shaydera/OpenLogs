use std::collections::HashMap;

use thiserror::Error;

/// A wago.tools export lacks a column a table is read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("CSV is missing the column {0}")]
pub struct MissingColumn(pub &'static str);

#[derive(Debug, Error)]
pub(crate) enum CsvReadError {
    #[error(transparent)]
    Csv(#[from] csv::Error),
    #[error(transparent)]
    MissingColumn(#[from] MissingColumn),
}

impl CsvReadError {
    pub(crate) fn into_table_error<E: From<csv::Error> + From<MissingColumn>>(self) -> E {
        match self {
            Self::Csv(error) => error.into(),
            Self::MissingColumn(column) => column.into(),
        }
    }
}

pub(crate) fn column(
    headers: &csv::StringRecord,
    name: &'static str,
) -> Result<usize, MissingColumn> {
    headers
        .iter()
        .position(|header| header == name)
        .ok_or(MissingColumn(name))
}

pub(crate) fn field<T: std::str::FromStr>(record: &csv::StringRecord, col: usize) -> Option<T> {
    record.get(col)?.parse().ok()
}

pub(crate) fn numbers<const N: usize>(
    csv_bytes: &[u8],
    names: [&'static str; N],
) -> Result<Vec<[u32; N]>, CsvReadError> {
    Ok(signed(csv_bytes, names)?
        .into_iter()
        .filter_map(|row| {
            let mut values = [0; N];
            for (value, &v) in values.iter_mut().zip(&row) {
                *value = u32::try_from(v).ok()?;
            }
            Some(values)
        })
        .collect())
}

/// The named columns of every row where all of them are numbers.
pub(crate) fn signed<const N: usize>(
    csv_bytes: &[u8],
    names: [&'static str; N],
) -> Result<Vec<[i64; N]>, CsvReadError> {
    let mut reader = csv::Reader::from_reader(csv_bytes);
    let headers = reader.headers()?.clone();
    let mut cols = [0; N];
    for (col, name) in cols.iter_mut().zip(names) {
        *col = column(&headers, name)?;
    }
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record?;
        let mut values = [0; N];
        let complete = values
            .iter_mut()
            .zip(cols)
            .all(|(value, col)| field::<i64>(&record, col).map(|v| *value = v).is_some());
        if complete {
            rows.push(values);
        }
    }
    Ok(rows)
}

pub(crate) fn non_empty_texts(
    csv_bytes: &[u8],
    key: &'static str,
    text: &'static str,
) -> Result<HashMap<u32, String>, CsvReadError> {
    let mut reader = csv::Reader::from_reader(csv_bytes);
    let headers = reader.headers()?.clone();
    let key_col = column(&headers, key)?;
    let text_col = column(&headers, text)?;
    let mut texts = HashMap::new();
    for record in reader.records() {
        let record = record?;
        if let (Some(id), Some(value)) = (field::<u32>(&record, key_col), record.get(text_col))
            && !value.is_empty()
        {
            texts.insert(id, value.to_string());
        }
    }
    Ok(texts)
}
