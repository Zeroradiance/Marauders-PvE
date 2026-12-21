
undefined8 * FUN_1409e09a0(undefined8 *param_1)

{
  longlong *plVar1;
  int iVar2;
  int iVar3;
  undefined8 uVar4;
  longlong lVar5;
  longlong local_28;
  undefined8 local_20;
  
  FUN_142bec7c0();
  *param_1 = &PTR_LAB_14409de08;
  plVar1 = param_1 + 0x52;
  param_1[0x4d] = 0;
  param_1[0x21] = &PTR_LAB_14409e278;
  param_1[0x4e] = 0;
  param_1[0x50] = 0;
  param_1[0x51] = 0;
  *plVar1 = 0;
  param_1[0x53] = 0;
  param_1[0x54] = 0;
  param_1[0x55] = 0;
  param_1[0x56] = 0;
  param_1[0x57] = 0;
  *(undefined1 *)(param_1 + 0x4c) = 0;
  uVar4 = FUN_1427d8240();
  param_1[0x4f] = uVar4;
  local_28 = 0;
  local_20 = 0;
  FUN_1407f1030(&local_28,0x40);
  local_20._0_4_ = (int)local_20 + 0x40;
  if (local_20._4_4_ < (int)local_20) {
    FUN_1407f0b50(&local_28);
  }
  iVar3 = local_20._4_4_;
  iVar2 = (int)local_20;
  lVar5 = local_28;
  FUN_1408b7170(local_28,0x40,"https://1lv5atybp2.execute-api.eu-central-1.amazonaws.com/prod/",0x40
                ,0x3f);
  if (plVar1 != &local_28) {
    if (*plVar1 != 0) {
      FUN_141962110();
    }
    *plVar1 = lVar5;
    *(int *)(param_1 + 0x53) = iVar2;
    *(int *)((longlong)param_1 + 0x29c) = iVar3;
    lVar5 = 0;
  }
  if (lVar5 != 0) {
    FUN_141962110(lVar5);
  }
  return param_1;
}


