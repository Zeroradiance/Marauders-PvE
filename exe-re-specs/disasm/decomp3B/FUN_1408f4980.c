
void FUN_1408f4980(longlong param_1,undefined8 param_2,longlong *param_3,int param_4)

{
  void *_Src;
  int iVar1;
  undefined2 *puVar2;
  int iVar3;
  longlong lVar4;
  undefined2 *puVar5;
  int iVar6;
  undefined8 *puVar7;
  undefined8 *puVar8;
  undefined2 *local_48;
  int local_40;
  undefined4 local_3c;
  
  puVar8 = *(undefined8 **)(param_1 + 0x12e0);
  puVar7 = puVar8 + (longlong)*(int *)(param_1 + 0x12e8) * 2;
  do {
    if (puVar8 == puVar7) {
      lVar4 = *param_3;
LAB_1408f4ac0:
      if (lVar4 != 0) {
        FUN_141962110();
      }
      return;
    }
    local_40 = *(int *)(puVar8 + 1);
    lVar4 = (longlong)local_40;
    puVar5 = (undefined2 *)0x0;
    _Src = (void *)*puVar8;
    local_48 = (undefined2 *)0x0;
    if (local_40 == 0) {
      local_3c = 0;
    }
    else {
      FUN_1407f0780(&local_48,local_40,0);
      puVar5 = local_48;
      memcpy(local_48,_Src,lVar4 * 2);
    }
    iVar6 = local_40;
    puVar2 = &DAT_1440413c0;
    if (local_40 != 0) {
      puVar2 = puVar5;
    }
    iVar1 = FUN_1419181a0(param_3,puVar2,1,0,0xffffffff);
    if (iVar1 != -1) {
      iVar1 = *(int *)(param_1 + 0x1c10);
      iVar3 = 0;
      if (iVar1 != 0) {
        do {
          if ((-1 < iVar3) && (iVar3 < iVar1)) {
            puVar2 = &DAT_1440413c0;
            if (iVar6 != 0) {
              puVar2 = puVar5;
            }
            iVar1 = FUN_1419181a0(*(longlong *)(param_1 + 0x1c08) + (longlong)iVar3 * 0x18,puVar2,1,
                                  0,0xffffffff);
            if (iVar1 != -1) {
              iVar6 = 1;
              if (param_4 != 0) {
                iVar6 = param_4;
              }
              *(float *)(*(longlong *)(param_1 + 0x1c08) + 0x10 + (longlong)iVar3 * 0x18) =
                   (float)iVar6;
              if (puVar5 != (undefined2 *)0x0) {
                FUN_141962110(puVar5);
              }
              lVar4 = *param_3;
              goto LAB_1408f4ac0;
            }
          }
          iVar1 = *(int *)(param_1 + 0x1c10);
          iVar3 = iVar3 + 1;
        } while (iVar3 != iVar1);
      }
    }
    if (puVar5 != (undefined2 *)0x0) {
      FUN_141962110(puVar5);
    }
    puVar8 = puVar8 + 2;
  } while( true );
}


