
void FUN_140a4d0b0(undefined8 param_1,longlong param_2)

{
  int iVar1;
  void *_Src;
  undefined8 *puVar2;
  int iVar3;
  longlong *plVar4;
  bool bVar5;
  undefined1 local_res10 [16];
  int local_res20 [2];
  longlong *local_58;
  ulonglong local_50;
  undefined8 *local_48;
  int local_40;
  undefined4 local_3c;
  
  local_res20[0] = 0;
  FUN_141c29280();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,local_res20);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),local_res20);
  }
  bVar5 = local_res20[0] != 0;
  local_58 = (longlong *)0x0;
  local_50 = 0;
  FUN_141c00c10();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,&local_58);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),&local_58);
  }
  local_res10[0] = 0;
  FUN_141be73a0();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,local_res10);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),local_res10);
  }
  plVar4 = local_58;
  iVar3 = (int)local_50;
  local_48 = (undefined8 *)0x0;
  local_40 = (int)local_50;
  *(ulonglong *)(param_2 + 0x20) =
       (ulonglong)(*(longlong *)(param_2 + 0x20) != 0) + *(longlong *)(param_2 + 0x20);
  if ((int)local_50 == 0) {
    local_3c = 0;
  }
  else {
    FUN_1407f06f0(&local_48,local_50 & 0xffffffff,0);
    puVar2 = local_48;
    do {
      *puVar2 = 0;
      iVar1 = (int)plVar4[1];
      _Src = (void *)*plVar4;
      *(int *)(puVar2 + 1) = iVar1;
      if (iVar1 == 0) {
        *(undefined4 *)((longlong)puVar2 + 0xc) = 0;
      }
      else {
        FUN_1407f0780(puVar2,iVar1,0);
        memcpy((void *)*puVar2,_Src,(longlong)iVar1 * 2);
      }
      puVar2 = puVar2 + 2;
      plVar4 = plVar4 + 2;
      iVar3 = iVar3 + -1;
    } while (iVar3 != 0);
  }
  FUN_1408f7850(param_1,bVar5,&local_48,local_res10[0]);
  plVar4 = local_58;
  for (iVar3 = (int)local_50; iVar3 != 0; iVar3 = iVar3 + -1) {
    if (*plVar4 != 0) {
      FUN_141962110();
    }
    plVar4 = plVar4 + 2;
  }
  if (local_58 != (longlong *)0x0) {
    FUN_141962110(local_58);
  }
  return;
}


