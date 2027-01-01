UPDATE `kimai2_ext_approval_status` SET `name` = 'submitted' WHERE (`name` = 'approved');
UPDATE `kimai2_ext_approval_status` SET `name` = 'approved' WHERE (`name` = 'granted');
