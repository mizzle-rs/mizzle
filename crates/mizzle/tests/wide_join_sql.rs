//! Queries of sixteen tables, the most that one query can read. The seventeenth
//! is the trybuild case `join_a_seventeenth_table`.

use mizzle::prelude::*;

macro_rules! one_column_tables {
    ($($name:ident $table:literal),+) => {
        $(
            #[derive(Table)]
            #[table(name = $table)]
            struct $name {
                id: i32,
            }
        )+
    };
}

one_column_tables!(
    T1 "t1", T2 "t2", T3 "t3", T4 "t4", T5 "t5", T6 "t6", T7 "t7", T8 "t8",
    T9 "t9", T10 "t10", T11 "t11", T12 "t12", T13 "t13", T14 "t14", T15 "t15", T16 "t16"
);

type SixteenTables = (
    T1Table,
    Option<T2Table>,
    T3Table,
    T4Table,
    Option<T5Table>,
    T6Table,
    T7Table,
    T8Table,
    T9Table,
    T10Table,
    T11Table,
    T12Table,
    T13Table,
    T14Table,
    T15Table,
    Option<T16Table>,
);

fn sixteen_tables<C: mizzle::ColumnList>(columns: C) -> Select<SixteenTables, (), C> {
    select(columns)
        .from(t1)
        .left_join(t2, eq(t2.id, t1.id))
        .inner_join(t3, eq(t3.id, t2.id))
        .inner_join(t4, eq(t4.id, t3.id))
        .left_join(t5, eq(t5.id, t4.id))
        .inner_join(t6, eq(t6.id, t5.id))
        .inner_join(t7, eq(t7.id, t6.id))
        .inner_join(t8, eq(t8.id, t7.id))
        .inner_join(t9, eq(t9.id, t8.id))
        .inner_join(t10, eq(t10.id, t9.id))
        .inner_join(t11, eq(t11.id, t10.id))
        .inner_join(t12, eq(t12.id, t11.id))
        .inner_join(t13, eq(t13.id, t12.id))
        .inner_join(t14, eq(t14.id, t13.id))
        .inner_join(t15, eq(t15.id, t14.id))
        .left_join(t16, eq(t16.id, t15.id))
}

#[test]
fn a_select_joins_up_to_sixteen_tables() {
    let (sql, _) = sixteen_tables(()).where_(eq(t16.id, t9.id)).to_sql();
    assert_eq!(
        sql,
        r#"select "t1"."id", "t2"."id", "t3"."id", "t4"."id", "t5"."id", "t6"."id", "t7"."id", "t8"."id", "t9"."id", "t10"."id", "t11"."id", "t12"."id", "t13"."id", "t14"."id", "t15"."id", "t16"."id" from "t1" left join "t2" on "t2"."id" = "t1"."id" inner join "t3" on "t3"."id" = "t2"."id" inner join "t4" on "t4"."id" = "t3"."id" left join "t5" on "t5"."id" = "t4"."id" inner join "t6" on "t6"."id" = "t5"."id" inner join "t7" on "t7"."id" = "t6"."id" inner join "t8" on "t8"."id" = "t7"."id" inner join "t9" on "t9"."id" = "t8"."id" inner join "t10" on "t10"."id" = "t9"."id" inner join "t11" on "t11"."id" = "t10"."id" inner join "t12" on "t12"."id" = "t11"."id" inner join "t13" on "t13"."id" = "t12"."id" inner join "t14" on "t14"."id" = "t13"."id" inner join "t15" on "t15"."id" = "t14"."id" left join "t16" on "t16"."id" = "t15"."id" where "t16"."id" = "t9"."id""#
    );
}

#[test]
fn a_list_and_a_group_name_the_last_tables() {
    let (sql, _) = sixteen_tables((t16.id, (t9.id, t15.id), t10))
        .order_by(t11.id)
        .to_sql();
    assert!(
        sql.starts_with(r#"select "t16"."id", "t9"."id", "t15"."id", "t10"."id" from "t1" "#),
        "{sql}"
    );
    assert!(sql.ends_with(r#" order by "t11"."id""#), "{sql}");
}

#[test]
fn an_update_reads_up_to_sixteen_tables_with_its_own() {
    let (sql, _) = update(t1)
        .from(t2)
        .inner_join(t3, eq(t3.id, t2.id))
        .inner_join(t4, eq(t4.id, t3.id))
        .inner_join(t5, eq(t5.id, t4.id))
        .inner_join(t6, eq(t6.id, t5.id))
        .inner_join(t7, eq(t7.id, t6.id))
        .inner_join(t8, eq(t8.id, t7.id))
        .inner_join(t9, eq(t9.id, t8.id))
        .inner_join(t10, eq(t10.id, t9.id))
        .inner_join(t11, eq(t11.id, t10.id))
        .inner_join(t12, eq(t12.id, t11.id))
        .inner_join(t13, eq(t13.id, t12.id))
        .inner_join(t14, eq(t14.id, t13.id))
        .inner_join(t15, eq(t15.id, t14.id))
        .inner_join(t16, eq(t16.id, t15.id))
        .set(t1.id, t16.id)
        .where_(eq(t1.id, t2.id))
        .to_sql();
    assert_eq!(
        sql,
        r#"update "t1" set "id" = "t16"."id" from "t2" inner join "t3" on "t3"."id" = "t2"."id" inner join "t4" on "t4"."id" = "t3"."id" inner join "t5" on "t5"."id" = "t4"."id" inner join "t6" on "t6"."id" = "t5"."id" inner join "t7" on "t7"."id" = "t6"."id" inner join "t8" on "t8"."id" = "t7"."id" inner join "t9" on "t9"."id" = "t8"."id" inner join "t10" on "t10"."id" = "t9"."id" inner join "t11" on "t11"."id" = "t10"."id" inner join "t12" on "t12"."id" = "t11"."id" inner join "t13" on "t13"."id" = "t12"."id" inner join "t14" on "t14"."id" = "t13"."id" inner join "t15" on "t15"."id" = "t14"."id" inner join "t16" on "t16"."id" = "t15"."id" where "t1"."id" = "t2"."id""#
    );
}
