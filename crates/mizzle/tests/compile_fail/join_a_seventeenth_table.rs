// A select joins at most sixteen tables. rustc reports a method's unmet
// where clause as E0599, naming the method and the sixteen-table select.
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
    T1 "t1", T2 "t2", T3 "t3", T4 "t4", T5 "t5", T6 "t6", T7 "t7", T8 "t8", T9 "t9",
    T10 "t10", T11 "t11", T12 "t12", T13 "t13", T14 "t14", T15 "t15", T16 "t16", T17 "t17"
);

fn main() {
    let _ = select(())
        .from(t1)
        .inner_join(t2, eq(t2.id, t1.id))
        .inner_join(t3, eq(t3.id, t1.id))
        .inner_join(t4, eq(t4.id, t1.id))
        .inner_join(t5, eq(t5.id, t1.id))
        .inner_join(t6, eq(t6.id, t1.id))
        .inner_join(t7, eq(t7.id, t1.id))
        .inner_join(t8, eq(t8.id, t1.id))
        .inner_join(t9, eq(t9.id, t1.id))
        .inner_join(t10, eq(t10.id, t1.id))
        .inner_join(t11, eq(t11.id, t1.id))
        .inner_join(t12, eq(t12.id, t1.id))
        .inner_join(t13, eq(t13.id, t1.id))
        .inner_join(t14, eq(t14.id, t1.id))
        .inner_join(t15, eq(t15.id, t1.id))
        .inner_join(t16, eq(t16.id, t1.id))
        .inner_join(t17, eq(t17.id, t1.id));
}
