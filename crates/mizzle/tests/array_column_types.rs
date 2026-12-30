//! The types of array columns, ported from Drizzle's
//! `type-tests/pg/array-dimensions.ts` and `array-defaults.ts`: one `Vec` for
//! each dimension, in an `Option` when the column is nullable.

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

fn first_numbers() -> Option<Vec<i32>> {
    Some(vec![1])
}

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::{FromValue, IntoValue, Table};

    use super::first_numbers;

    #[derive(Clone, IntoValue, FromValue)]
    pub enum Tag {
        Tag1,
        Tag2,
    }

    #[derive(Table)]
    #[table(name = "table_1d")]
    pub struct Table1D {
        id: i32,
        tags: Vec<String>,
        scores: Option<Vec<i32>>,
    }

    #[derive(Table)]
    #[table(name = "table_2d")]
    pub struct Table2D {
        id: i32,
        matrix: Vec<Vec<i32>>,
    }

    #[derive(Table)]
    #[table(name = "table_3d")]
    pub struct Table3D {
        id: i32,
        cube: Option<Vec<Vec<Vec<i32>>>>,
    }

    #[derive(Table)]
    #[table(name = "table_with_type")]
    pub struct TableWithType {
        id: i32,
        custom_tags: Vec<Tag>,
    }

    #[derive(Table)]
    #[table(name = "table_high_dim")]
    pub struct TableHighDim {
        id: i32,
        dim4: Vec<Vec<Vec<Vec<i32>>>>,
        dim5: Vec<Vec<Vec<Vec<Vec<i32>>>>>,
    }

    #[derive(Table)]
    #[table(name = "t")]
    pub struct WithDefaults {
        #[column(default = Some(vec![1, 2]))]
        arr: Option<Vec<i32>>,
        #[column(default = Some(vec![vec![1], vec![2, 3]]))]
        matrix: Option<Vec<Vec<i32>>>,
        #[column(default = Some(vec![Tag::Tag1]))]
        branded: Option<Vec<Tag>>,
        #[column(default_fn = first_numbers)]
        r#fn: Option<Vec<i32>>,
    }
}

use tables::{Tag, t, table_1d, table_2d, table_3d, table_high_dim, table_with_type};

// drizzle-orm/type-tests/pg/array-dimensions.ts:37, :38, :62 and :63
// Drizzle writes `.array().notNull()` in either order. A `Vec` has one form.
#[test]
fn a_one_dimensional_array_reads_as_a_vec() {
    let query = select((table_1d.tags, table_1d.scores)).from(table_1d);
    assert_row::<(Vec<String>, Option<Vec<i32>>), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/array-dimensions.ts:44, :48, :83 and :84
#[test]
fn each_dimension_is_one_vec() {
    assert_row::<(Vec<Vec<i32>>,), _, _, _>(&select((table_2d.matrix,)).from(table_2d));
    assert_row::<(Option<Vec<Vec<Vec<i32>>>>,), _, _, _>(&select((table_3d.cube,)).from(table_3d));

    let high = select((table_high_dim.dim4, table_high_dim.dim5)).from(table_high_dim);
    assert_row::<(Vec<Vec<Vec<Vec<i32>>>>, Vec<Vec<Vec<Vec<Vec<i32>>>>>), _, _, _>(&high);
}

// drizzle-orm/type-tests/pg/array-dimensions.ts:41 and :45
#[test]
fn an_insert_takes_the_same_types() {
    let tags = PartialRow::new(table_1d)
        .set(table_1d.id, 1)
        .set(table_1d.tags, vec!["a".to_owned()]);
    let (sql, params) = insert(table_1d).values(&tags).to_sql();
    assert_eq!(
        sql,
        r#"insert into "table_1d" ("id", "tags", "scores") values ($1, $2, default)"#
    );
    let tag = Value::Text("a".to_owned());
    assert_eq!(params, [Value::I32(1), Value::Array(vec![tag])]);

    let matrix = PartialRow::new(table_2d).set(table_2d.matrix, vec![vec![1], vec![2]]);
    let rows = vec![
        Value::Array(vec![Value::I32(1)]),
        Value::Array(vec![Value::I32(2)]),
    ];
    assert_eq!(
        insert(table_2d).values(&matrix).to_sql().1,
        [Value::Array(rows)]
    );
}

// drizzle-orm/type-tests/pg/array-dimensions.ts:73
#[test]
fn the_elements_can_be_a_type_of_your_own() {
    let query = select((table_with_type.custom_tags,)).from(table_with_type);
    assert_row::<(Vec<Tag>,), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/array-defaults.ts:12, :13 and :14
#[test]
fn a_default_does_not_change_the_type() {
    let query = select((t.arr, t.matrix, t.branded, t.r#fn)).from(t);
    type Row = (
        Option<Vec<i32>>,
        Option<Vec<Vec<i32>>>,
        Option<Vec<Tag>>,
        Option<Vec<i32>>,
    );
    assert_row::<Row, _, _, _>(&query);
}
