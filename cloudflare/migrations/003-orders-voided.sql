-- 0.9.7：订单软删除（作废）。
--
-- 作废的单仍留在 orders 里显示「已删除」，但不计入销售额/佣金/中奖/汇总。
-- 与同步墓碑 deleted 区分：deleted=1 是真删，voided=1 是留痕作废。
-- 仅执行一次；重跑会因列已存在而报错，可忽略。

ALTER TABLE orders ADD COLUMN voided INTEGER NOT NULL DEFAULT 0;
