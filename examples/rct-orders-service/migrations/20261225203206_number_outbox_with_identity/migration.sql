ALTER TABLE "orders"."outbox" ALTER COLUMN "id" DROP DEFAULT;--> statement-breakpoint
ALTER SEQUENCE "orders"."outbox_id_seq" RENAME TO "mizzle_replaced_serial";--> statement-breakpoint
ALTER TABLE "orders"."outbox" ALTER COLUMN "id" SET DATA TYPE bigint USING "id"::bigint;--> statement-breakpoint
ALTER TABLE "orders"."outbox" ALTER COLUMN "id" ADD GENERATED ALWAYS AS IDENTITY (sequence name "orders"."outbox_id_seq" INCREMENT BY 1 MINVALUE 1 MAXVALUE 9223372036854775807 START WITH 1 CACHE 1);--> statement-breakpoint
SELECT setval('"orders"."outbox_id_seq"', (SELECT GREATEST(MAX("id") + 1, (SELECT last_value + is_called::int FROM "orders"."mizzle_replaced_serial"), 1) FROM "orders"."outbox"), false);--> statement-breakpoint
DROP SEQUENCE "orders"."mizzle_replaced_serial";