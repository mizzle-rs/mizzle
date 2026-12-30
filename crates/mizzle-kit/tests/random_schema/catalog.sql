-- One line for everything that a migration creates. Left out is what is different on purpose:
-- the order of columns, the name and the largest number of the sequence of a serial (#135), and
-- the casts in a default, which Postgres keeps from the old type of its column.
with
    schemas as (
        select oid, nspname
        from pg_namespace
        where nspname !~ '^pg_' and nspname <> 'information_schema'
    ),
    relations as (
        select c.oid, c.relkind, c.reloptions, format('%I.%I', n.nspname, c.relname) as name
        from pg_class c
        join schemas n on n.oid = c.relnamespace
    ),
    columns as (
        select r.name as relation, a.*, pg_get_expr(d.adbin, d.adrelid) as expression,
            case when a.attidentity = '' and r.relkind = 'r'
                then pg_get_serial_sequence(r.name, a.attname)
            end as serial
        from relations r
        join pg_attribute a on a.attrelid = r.oid and a.attnum > 0 and not a.attisdropped
        left join pg_attrdef d on d.adrelid = r.oid and d.adnum = a.attnum
        where r.relkind in ('r', 'v', 'm')
    )
select format('schema %I', nspname) from schemas
union all
select format(
    'column %s.%I %s, not null: %s, identity: %s, generated: %s, default: %s',
    relation, attname, format_type(atttypid, atttypmod), attnotnull, attidentity, attgenerated,
    case when serial is not null then 'serial' else regexp_replace(
        translate(expression, '()', ''),
        '::(integer|bigint|numeric|text|character varying|regclass)([0-9,]*)(\[\])?', '', 'g'
    ) end
)
from columns
union all
select format('constraint %s.%I %s', r.name, c.conname, pg_get_constraintdef(c.oid))
from relations r
join pg_constraint c on c.conrelid = r.oid
union all
select pg_get_indexdef(i.indexrelid) || ' ' || coalesce(r.reloptions::text, '')
from relations r
join pg_index i on i.indexrelid = r.oid
union all
select format(
    'sequence %s, start: %s, from %s to %s, step: %s, cycle: %s, cache: %s',
    r.name, s.seqstart, s.seqmin, s.seqmax, s.seqincrement, s.seqcycle, s.seqcache
)
from relations r
join pg_sequence s on s.seqrelid = r.oid
where not exists (select from columns where serial::regclass = r.oid)
union all
select format(
    'enum %I.%I %s', n.nspname, t.typname,
    (select string_agg(enumlabel, ', ' order by enumsortorder) from pg_enum where enumtypid = t.oid)
)
from pg_type t
join schemas n on n.oid = t.typnamespace
where t.typtype = 'e'
union all
select format(
    'view %s %s with (%s) as %s', r.name, r.relkind,
    (select string_agg(option, ', ' order by option) from unnest(r.reloptions) option),
    pg_get_viewdef(r.oid)
)
from relations r
where r.relkind in ('v', 'm')
