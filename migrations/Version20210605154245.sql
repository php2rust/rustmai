DROP INDEX UNIQ_B9AC5BCE92FC23A8 ON kimai2_users;
DROP INDEX UNIQ_B9AC5BCEA0D96FBF ON kimai2_users;
ALTER TABLE kimai2_users DROP username_canonical, DROP email_canonical, DROP salt;
