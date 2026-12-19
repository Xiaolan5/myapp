-- 落单备注：随订单云同步，小票显示/打印在二维码上方。
-- 仅执行一次；重跑会因列已存在而报错，可忽略。

ALTER TABLE orders ADD COLUMN remark TEXT NOT NULL DEFAULT '';
