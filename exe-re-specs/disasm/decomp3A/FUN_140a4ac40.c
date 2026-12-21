
void FUN_140a4ac40(undefined8 param_1,longlong param_2)

{
  int iVar1;
  int iVar2;
  longlong *plVar3;
  undefined4 *puVar4;
  longlong local_28;
  undefined8 local_20;
  longlong local_18;
  undefined8 local_10;
  
  local_28 = 0;
  local_20 = 0;
  *(undefined8 *)(param_2 + 0x38) = 0;
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,&local_28);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),&local_28);
  }
  local_18 = 0;
  local_10 = 0;
  plVar3 = &local_28;
  if (*(longlong **)(param_2 + 0x38) != (longlong *)0x0) {
    plVar3 = *(longlong **)(param_2 + 0x38);
  }
  FUN_141c2a250();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,&local_18);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),&local_18);
  }
  *(ulonglong *)(param_2 + 0x20) =
       (ulonglong)(*(longlong *)(param_2 + 0x20) != 0) + *(longlong *)(param_2 + 0x20);
  _guard_check_icall(param_1,plVar3,&local_18);
  if (local_18 != 0) {
    FUN_141962110();
  }
  if ((int)local_20 != 0) {
    puVar4 = (undefined4 *)(local_28 + 0x58);
    iVar1 = (int)local_20;
    do {
      plVar3 = *(longlong **)(puVar4 + 2);
      for (iVar2 = puVar4[4]; iVar2 != 0; iVar2 = iVar2 + -1) {
        if (*plVar3 != 0) {
          FUN_141962110();
        }
        plVar3 = plVar3 + 3;
      }
      if (*(longlong *)(puVar4 + 2) != 0) {
        FUN_141962110();
      }
      *puVar4 = 0;
      if (*(longlong *)(puVar4 + -2) != 0) {
        FUN_141962110();
      }
      FUN_140a44100(puVar4 + -0x12,0);
      if (*(longlong *)(puVar4 + -10) != 0) {
        FUN_141962110();
      }
      if (*(longlong *)(puVar4 + -0x12) != 0) {
        FUN_141962110();
      }
      if (*(longlong *)(puVar4 + -0x16) != 0) {
        FUN_141962110();
      }
      puVar4 = puVar4 + 0x1c;
      iVar1 = iVar1 + -1;
    } while (iVar1 != 0);
  }
  if (local_28 != 0) {
    FUN_141962110();
  }
  return;
}


