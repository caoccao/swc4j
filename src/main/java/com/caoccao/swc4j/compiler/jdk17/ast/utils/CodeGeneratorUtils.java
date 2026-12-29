/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.clazz.Swc4jAstParam;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstParamOrTsParamProp;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPropName;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsParamProp;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.memory.LoopLabelInfo;
import com.caoccao.swc4j.compiler.memory.PatchInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Utility class for code generation helpers.
 */
public final class CodeGeneratorUtils {
    private CodeGeneratorUtils() {
    }

    /**
     * Emits a backward goto instruction to a previously-seen label, using a placeholder
     * followed by short offset patching.
     *
     * @param code        the code builder
     * @param targetLabel the bytecode offset of the backward jump target
     */
    public static void emitBackwardGoto(CodeBuilder code, int targetLabel) {
        code.gotoLabel(0);
        int backwardGotoOffsetPos = code.getCurrentOffset() - 2;
        int backwardGotoOpcodePos = code.getCurrentOffset() - 3;
        int backwardGotoOffset = targetLabel - backwardGotoOpcodePos;
        code.patchShort(backwardGotoOffsetPos, backwardGotoOffset);
    }

    /**
     * Emit a jump if its place can be reached.
     *
     * @param code the code builder
     * @return the branches to patch, see {@link #patchBranches(CodeBuilder, List)}
     */
    public static List<Integer> generateGoto(CodeBuilder code) {
        if (!code.isReachable()) {
            return List.of();
        }
        int gotoPc = code.getCurrentOffset();
        code.gotoLabel(0);
        return List.of(gotoPc);
    }

    /**
     * Generates the appropriate return bytecode based on the return type.
     *
     * @param code           the code builder
     * @param returnTypeInfo the return type information
     */
    public static void generateReturn(CodeBuilder code, ReturnTypeInfo returnTypeInfo) {
        switch (returnTypeInfo.type()) {
            case VOID -> code.returnVoid();
            case INT, BOOLEAN, BYTE, CHAR, SHORT -> code.ireturn();
            case LONG -> code.lreturn();
            case FLOAT -> code.freturn();
            case DOUBLE -> code.dreturn();
            case STRING, OBJECT -> code.areturn();
        }
    }

    /**
     * Generates bytecode to create and populate a varargs array from the given arguments.
     * <p>
     * This method creates an array of the specified type, then iterates over the arguments
     * starting at {@code startIndex}, generating each argument expression and storing it
     * into the array with the appropriate array store instruction.
     *
     * @param compiler      the bytecode compiler
     * @param code          the code builder
     * @param classWriter   the class writer (for constant pool access)
     * @param exprs         the list of argument expressions
     * @param startIndex    the index in {@code exprs} where varargs begin
     * @param componentType the JVM type descriptor of the array component (e.g., {@code "Ljava/lang/String;"})
     * @throws Swc4jByteCodeCompilerException if code generation fails
     */
    public static void generateVarargsArray(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            List<ISwc4jAstExpr> exprs,
            int startIndex,
            String componentType) throws Swc4jByteCodeCompilerException {
        int varargCount = exprs.size() - startIndex;
        loadInt(code, classWriter, varargCount);
        newArray(code, classWriter, componentType);
        for (int i = 0; i < varargCount; i++) {
            code.dup();
            loadInt(code, classWriter, i);
            compiler.getExpressionProcessor().generateValue(
                    code, classWriter, exprs.get(startIndex + i), componentType);
            storeArrayElement(code, componentType);
        }
    }

    /**
     * Get the pattern of a constructor parameter, which may be a parameter property.
     *
     * @param compiler the compiler
     * @param param    the parameter
     * @return the pattern
     * @throws Swc4jByteCodeCompilerException if the parameter has no pattern
     */
    public static ISwc4jAstPat getConstructorPat(ByteCodeCompiler compiler, ISwc4jAstParamOrTsParamProp param)
            throws Swc4jByteCodeCompilerException {
        if (param instanceof Swc4jAstParam astParam) {
            return astParam.getPat();
        }
        if (param instanceof Swc4jAstTsParamProp tsParamProp && tsParamProp.getParam() instanceof ISwc4jAstPat pat) {
            return pat;
        }
        throw new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), param,
                "Unsupported constructor parameter property pattern");
    }

    /**
     * Gets the method name from a property name AST node.
     *
     * @param propName the property name AST node
     * @return the method name as a string
     */
    public static String getMethodName(ISwc4jAstPropName propName) {
        if (propName instanceof Swc4jAstStr str) {
            return str.getValue();
        }
        return propName.toString();
    }

    /**
     * Returns the number of local variable slots required for a type.
     *
     * @param type the type descriptor
     * @return 2 for long/double, 1 for all other types
     */
    public static int getSlotSize(String type) {
        return (ConstantJavaType.ABBR_LONG.equals(type) || ConstantJavaType.ABBR_DOUBLE.equals(type)) ? 2 : 1;
    }

    /**
     * Load the element of the array and the index on the stack.
     *
     * @param code          the code builder
     * @param componentType the type of the elements
     */
    public static void loadArrayElement(CodeBuilder code, String componentType) {
        switch (componentType) {
            case ConstantJavaType.ABBR_BOOLEAN, ConstantJavaType.ABBR_BYTE -> code.baload();
            case ConstantJavaType.ABBR_CHARACTER -> code.caload();
            case ConstantJavaType.ABBR_SHORT -> code.saload();
            case ConstantJavaType.ABBR_INTEGER -> code.iaload();
            case ConstantJavaType.ABBR_LONG -> code.laload();
            case ConstantJavaType.ABBR_FLOAT -> code.faload();
            case ConstantJavaType.ABBR_DOUBLE -> code.daload();
            default -> code.aaload();
        }
    }

    /**
     * Load zero, false or null.
     *
     * @param code the code builder
     * @param type the type of the value
     */
    public static void loadDefaultValue(CodeBuilder code, String type) {
        switch (type) {
            case ConstantJavaType.ABBR_INTEGER, ConstantJavaType.ABBR_BOOLEAN, ConstantJavaType.ABBR_BYTE,
                 ConstantJavaType.ABBR_CHARACTER, ConstantJavaType.ABBR_SHORT -> code.iconst(0);
            case ConstantJavaType.ABBR_LONG -> code.lconst(0);
            case ConstantJavaType.ABBR_FLOAT -> code.fconst(0);
            case ConstantJavaType.ABBR_DOUBLE -> code.dconst(0);
            default -> code.aconst_null();
        }
    }

    /**
     * Load an int constant of any size.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param value       the value
     */
    public static void loadInt(CodeBuilder code, ClassWriter classWriter, int value) {
        if (value >= Short.MIN_VALUE && value <= Short.MAX_VALUE) {
            code.iconst(value);
        } else {
            code.ldc(classWriter.getConstantPool().addInteger(value));
        }
    }

    /**
     * Generates bytecode to load a parameter from a local variable slot.
     *
     * @param code      the code builder
     * @param slot      the local variable slot index
     * @param paramType the parameter type descriptor
     */
    public static void loadParameter(CodeBuilder code, int slot, String paramType) {
        switch (paramType) {
            case ConstantJavaType.ABBR_INTEGER, ConstantJavaType.ABBR_BOOLEAN, ConstantJavaType.ABBR_BYTE,
                 ConstantJavaType.ABBR_CHARACTER, ConstantJavaType.ABBR_SHORT -> code.iload(slot);
            case ConstantJavaType.ABBR_LONG -> code.lload(slot);
            case ConstantJavaType.ABBR_FLOAT -> code.fload(slot);
            case ConstantJavaType.ABBR_DOUBLE -> code.dload(slot);
            default -> code.aload(slot);
        }
    }

    /**
     * Create an array with the length on the stack.
     *
     * @param code          the code builder
     * @param classWriter   the class writer
     * @param componentType the type of the elements
     */
    public static void newArray(CodeBuilder code, ClassWriter classWriter, String componentType) {
        if (TypeConversionUtils.isPrimitiveType(componentType)) {
            code.newarray(TypeConversionUtils.getNewarrayTypeCode(componentType));
        } else {
            code.anewarray(classWriter.getConstantPool().addClass(TypeConversionUtils.toInternalName(componentType)));
        }
    }

    /**
     * Let branches jump to the current place.
     *
     * @param code     the code builder
     * @param branches the offsets of the branches, whose offsets have two bytes
     */
    public static void patchBranches(CodeBuilder code, List<Integer> branches) {
        int target = code.getCurrentOffset();
        for (int branch : branches) {
            code.patchShort(branch + 1, target - branch);
        }
    }

    /**
     * Patches all recorded positions in a label to jump to the given target offset.
     * Works for both break and continue labels.
     *
     * @param code         the code builder
     * @param label        the loop label info containing patch positions
     * @param targetOffset the bytecode offset to jump to
     */
    public static void patchLabelPositions(CodeBuilder code, LoopLabelInfo label, int targetOffset) {
        for (PatchInfo patchInfo : label.getPatchPositions()) {
            int offset = targetOffset - patchInfo.opcodePos();
            code.patchInt(patchInfo.offsetPos(), offset);
        }
    }

    /**
     * Emits the array store instruction for the given component type.
     *
     * @param code          the code builder
     * @param componentType the descriptor of the array component type
     */
    public static void storeArrayElement(CodeBuilder code, String componentType) {
        switch (componentType) {
            case ConstantJavaType.ABBR_BOOLEAN, ConstantJavaType.ABBR_BYTE -> code.bastore();
            case ConstantJavaType.ABBR_CHARACTER -> code.castore();
            case ConstantJavaType.ABBR_SHORT -> code.sastore();
            case ConstantJavaType.ABBR_INTEGER -> code.iastore();
            case ConstantJavaType.ABBR_LONG -> code.lastore();
            case ConstantJavaType.ABBR_FLOAT -> code.fastore();
            case ConstantJavaType.ABBR_DOUBLE -> code.dastore();
            default -> code.aastore();
        }
    }

    /**
     * Generates bytecode to store a value to a local variable slot.
     *
     * @param code the code builder
     * @param slot the local variable slot index
     * @param type the type descriptor
     */
    public static void storeVariable(CodeBuilder code, int slot, String type) {
        switch (type) {
            case ConstantJavaType.ABBR_INTEGER, ConstantJavaType.ABBR_BOOLEAN, ConstantJavaType.ABBR_BYTE,
                 ConstantJavaType.ABBR_CHARACTER, ConstantJavaType.ABBR_SHORT -> code.istore(slot);
            case ConstantJavaType.ABBR_LONG -> code.lstore(slot);
            case ConstantJavaType.ABBR_FLOAT -> code.fstore(slot);
            case ConstantJavaType.ABBR_DOUBLE -> code.dstore(slot);
            default -> code.astore(slot);
        }
    }
}
