
void FUN_140a48700(undefined8 param_1,longlong param_2)

{
  void *pvVar1;
  undefined4 *puVar2;
  longlong lVar3;
  undefined4 *puVar4;
  void *local_88;
  ulonglong local_80;
  void *local_78;
  ulonglong local_70;
  undefined4 local_68 [2];
  undefined8 local_60;
  undefined4 local_58 [2];
  undefined8 uStack_50;
  void *local_48;
  int local_40;
  undefined4 local_3c;
  void *local_38;
  int local_30;
  undefined4 local_2c;
  undefined4 local_28;
  undefined4 uStack_24;
  undefined4 uStack_20;
  undefined4 uStack_1c;
  undefined4 local_18;
  undefined4 uStack_14;
  undefined4 uStack_10;
  undefined4 uStack_c;
  
  local_78 = (void *)0x0;
  local_70 = 0;
  FUN_141c2a250();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,&local_78);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),&local_78);
  }
  local_88 = (void *)0x0;
  local_80 = 0;
  FUN_141c2a250();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,&local_88);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),&local_88);
  }
  FUN_141c43970(local_68,0);
  local_60 = 0;
  *(undefined8 *)(param_2 + 0x38) = 0;
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,local_68);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),local_68);
  }
  puVar4 = local_68;
  if (*(undefined4 **)(param_2 + 0x38) != (undefined4 *)0x0) {
    puVar4 = *(undefined4 **)(param_2 + 0x38);
  }
  FUN_141c43970(local_58,0);
  uStack_50 = 0;
  *(undefined8 *)(param_2 + 0x38) = 0;
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,local_58);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),local_58);
  }
  pvVar1 = local_88;
  local_48 = (void *)0x0;
  puVar2 = local_58;
  if (*(undefined4 **)(param_2 + 0x38) != (undefined4 *)0x0) {
    puVar2 = *(undefined4 **)(param_2 + 0x38);
  }
  *(ulonglong *)(param_2 + 0x20) =
       (ulonglong)(*(longlong *)(param_2 + 0x20) != 0) + *(longlong *)(param_2 + 0x20);
  local_18 = *puVar4;
  uStack_14 = puVar4[1];
  uStack_10 = puVar4[2];
  uStack_c = puVar4[3];
  lVar3 = (longlong)(int)local_80;
  local_40 = (int)local_80;
  local_28 = *puVar2;
  uStack_24 = puVar2[1];
  uStack_20 = puVar2[2];
  uStack_1c = puVar2[3];
  if ((int)local_80 == 0) {
    local_3c = 0;
  }
  else {
    FUN_1407f0780(&local_48,local_80 & 0xffffffff,0);
    memcpy(local_48,pvVar1,lVar3 * 2);
  }
  pvVar1 = local_78;
  lVar3 = (longlong)(int)local_70;
  local_38 = (void *)0x0;
  local_30 = (int)local_70;
  if ((int)local_70 == 0) {
    local_2c = 0;
  }
  else {
    FUN_1407f0780(&local_38,local_70 & 0xffffffff,0);
    memcpy(local_38,pvVar1,lVar3 * 2);
  }
  FUN_14093a1d0(param_1,&local_38,&local_48,&local_18,&local_28);
  if (local_88 != (void *)0x0) {
    FUN_141962110();
  }
  if (local_78 != (void *)0x0) {
    FUN_141962110();
  }
  return;
}


