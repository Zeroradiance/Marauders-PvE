
longlong FUN_1408e1fb0(longlong param_1)

{
  int iVar1;
  int iVar2;
  longlong lVar3;
  longlong local_1c8;
  undefined8 local_1c0;
  longlong local_1b8;
  int local_1b0;
  int local_1ac;
  longlong local_1a8;
  int local_1a0;
  int local_19c;
  longlong local_198;
  undefined8 local_190;
  undefined1 local_178 [352];
  
  lVar3 = *(longlong *)(param_1 + 0x2070);
  if (lVar3 == 0) {
    local_1b8 = 0;
    local_1a8 = 0;
    local_198 = 0;
    local_190 = 0;
    local_1c8 = 0;
    local_1c0 = 0;
    FUN_1407f1030(&local_1c8,0x15);
    local_1c0._0_4_ = (int)local_1c0 + 0x15;
    if (local_1c0._4_4_ < (int)local_1c0) {
      FUN_1407f0b50(&local_1c8);
    }
    iVar2 = local_1c0._4_4_;
    iVar1 = (int)local_1c0;
    lVar3 = local_1c8;
    FUN_1408b7170(local_1c8,0x15,"AKIATTSOFIM4F4HX224N",0x15,0x3f);
    if (local_1b8 != 0) {
      FUN_141962110();
    }
    local_1b8 = lVar3;
    local_1c8 = 0;
    local_1c0 = 0;
    local_1b0 = iVar1;
    local_1ac = iVar2;
    FUN_1407f1030(&local_1c8,0x29);
    local_1c0._0_4_ = (int)local_1c0 + 0x29;
    if (local_1c0._4_4_ < (int)local_1c0) {
      FUN_1407f0b50(&local_1c8);
    }
    iVar2 = local_1c0._4_4_;
    iVar1 = (int)local_1c0;
    lVar3 = local_1c8;
    FUN_1408b7170(local_1c8,0x29,"E1QcLPK0fJ90btDObYbXHl9x0DqQMAPaINsLERqx",0x29,0x3f);
    if (local_1a8 != 0) {
      FUN_141962110();
    }
    local_1a8 = lVar3;
    local_1a0 = iVar1;
    local_19c = iVar2;
    FUN_1408bec60(local_178);
    lVar3 = FUN_140b96910(&local_1b8,local_178);
    *(longlong *)(param_1 + 0x2070) = lVar3;
    FUN_1408c3490(local_178);
    if (local_198 != 0) {
      FUN_141962110();
    }
    if (local_1a8 != 0) {
      FUN_141962110();
    }
    if (local_1b8 != 0) {
      FUN_141962110();
    }
  }
  return lVar3;
}


